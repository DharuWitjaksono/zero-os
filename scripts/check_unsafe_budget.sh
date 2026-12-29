#!/usr/bin/env sh
set -eu

# Per-crate `unsafe` keyword budget gate for ZERO OS (all `[workspace]` members
# plus any crate under `crates/**`).
#
# Counting method (deterministic, zero external deps; uses POSIX sh + core Perl):
#   1. Discovers all workspace members from root `Cargo.toml` (including
#      `boot/uefi-loader` and `kernel/zero-kernel`) plus any `crates/*/Cargo.toml`.
#   2. Scans every `*.rs` file under `<member>/src/**` (sorted).
#   2. Strips Rust comments (`// ...` and nested `/* ... */`), string/byte-string
#      literals (including raw strings `r#*"..."#*` and `br#*"..."#*`), and char
#      literals (preserving lifetimes like `'a`).
#   3. Strips items annotated with `#[cfg(test)]` (both braced blocks like
#      `#[cfg(test)] mod tests { ... }` and single items ending in `;`).
#   4. Counts remaining whole-word occurrences of `(?<!\br#)\bunsafe\b`
#      (`unsafe {`, `unsafe fn`, `unsafe impl`, `unsafe trait`, `unsafe extern`,
#      etc.). Raw identifiers like `r#unsafe` and `unsafe_code` inside
#      `#![forbid(unsafe_code)]` are NOT counted.
#   5. Counts remaining whole-word occurrences of `(?<!\br#)\bstatic\s+mut\b`
#      and checks them against `[static_mut_budget]` (crates omitted from
#      `[static_mut_budget]` default to `0`, failing closed if any is added).
#   6. Verifies that every crate with budget `0` (and listed in `[require_forbid]`
#      when present) carries an active `#![forbid(unsafe_code)]` inner attribute
#      in `src/lib.rs` or `src/main.rs` (checked after stripping comments/strings).
#
# Fail-closed exit codes:
#   0 = all crates registered, within budget, and required forbid attributes intact
#   1 = any budget overrun, missing forbid attribute, unregistered/stale crate,
#       or missing/malformed config file

ROOT="${REPO_ROOT:-$(git rev-parse --show-toplevel)}"
CONFIG="${UNSAFE_BUDGET_CONFIG:-$ROOT/docs/unsafe_budget.toml}"

if ! command -v perl >/dev/null 2>&1; then
  echo "[unsafe-budget] ERROR: perl is required but not found in PATH." >&2
  exit 1
fi

if [ "${1:-}" = "--print-actual" ]; then
  PRINT_ACTUAL=1
else
  PRINT_ACTUAL=0
  if [ ! -f "$CONFIG" ]; then
    echo "[unsafe-budget] ERROR: baseline config not found: $CONFIG" >&2
    exit 1
  fi
fi

exec perl - "$ROOT" "$CONFIG" "$PRINT_ACTUAL" <<'PERL_EOF'
use strict;
use warnings;
use File::Find;

my ($root, $config_path, $print_actual) = @ARGV;
my $crates_dir = "$root/crates";

sub strip_comments_and_strings {
    my ($src) = @_;
    my $len = length($src);
    my $i = 0;
    my $out = '';

    while ($i < $len) {
        my $c = substr($src, $i, 1);
        my $c2 = ($i + 1 < $len) ? substr($src, $i, 2) : '';

        # Line comment //
        if ($c2 eq '//') {
            $out .= ' ';
            $i += 2;
            while ($i < $len && substr($src, $i, 1) ne "\n") {
                $i++;
            }
            next;
        }

        # Nested block comment /* ... */
        if ($c2 eq '/*') {
            my $depth = 1;
            $out .= ' ';
            $i += 2;
            while ($i < $len && $depth > 0) {
                my $p = ($i + 1 < $len) ? substr($src, $i, 2) : '';
                if ($p eq '/*') {
                    $depth++;
                    $i += 2;
                } elsif ($p eq '*/') {
                    $depth--;
                    $i += 2;
                } else {
                    $out .= "\n" if substr($src, $i, 1) eq "\n";
                    $i++;
                }
            }
            next;
        }

        # Raw string r#"..."# or br#"..."#
        my $rem = substr($src, $i);
        if ($rem =~ /\A(b?r(#*)")/) {
            my $prefix = $1;
            my $hashes = $2;
            $i += length($prefix);
            my $end_delim = '"' . $hashes;
            my $end_idx = index($src, $end_delim, $i);
            if ($end_idx == -1) {
                $out .= ' ';
                last;
            }
            my $body = substr($src, $i, $end_idx - $i);
            my $nl = ($body =~ tr/\n//);
            $out .= ' ' . ("\n" x $nl);
            $i = $end_idx + length($end_delim);
            next;
        }

        # Byte string b"..." or normal string "..."
        if ($c2 eq 'b"' || $c eq '"') {
            $i += ($c2 eq 'b"') ? 2 : 1;
            $out .= ' ';
            while ($i < $len) {
                my $ch = substr($src, $i, 1);
                if ($ch eq '\\') {
                    $i += 2;
                    next;
                }
                if ($ch eq "\n") {
                    $out .= "\n";
                }
                if ($ch eq '"') {
                    $i++;
                    last;
                }
                $i++;
            }
            next;
        }

        # Byte char b'x'
        if ($c2 eq "b'") {
            if (substr($src, $i) =~ /\Ab'(?:\\.|[^'\\])'/) {
                my $m = $&;
                $out .= ' ';
                $i += length($m);
                next;
            }
        }

        # Char literal 'x' / '\n' / '\x7f' / '\u{...}' (avoid matching lifetimes like 'a)
        if ($c eq "'") {
            if (substr($src, $i) =~ /\A'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^'\\])'/) {
                my $m = $&;
                $out .= ' ';
                $i += length($m);
                next;
            }
        }

        $out .= $c;
        $i++;
    }

    return $out;
}

sub strip_cfg_test_items {
    my ($src) = @_;
    my $pos = 0;

    while (1) {
        my $idx = index($src, '#[cfg(test)]', $pos);
        last if $idx == -1;

        my $len = length($src);
        my $j = $idx + length('#[cfg(test)]');
        my $depth = 0;
        my $done = 0;

        while ($j < $len) {
            my $ch = substr($src, $j, 1);
            if ($ch eq '[') {
                # Skip subsequent attribute #[...] attached to the same item
                my $adepth = 1;
                $j++;
                while ($j < $len && $adepth > 0) {
                    my $ac = substr($src, $j, 1);
                    $adepth++ if $ac eq '[';
                    $adepth-- if $ac eq ']';
                    $j++;
                }
                next;
            }
            if ($ch eq '{') {
                $depth = 1;
                $j++;
                while ($j < $len && $depth > 0) {
                    my $bc = substr($src, $j, 1);
                    $depth++ if $bc eq '{';
                    $depth-- if $bc eq '}';
                    $j++;
                }
                $done = 1;
                last;
            }
            if ($ch eq ';' && $depth == 0) {
                $j++;
                $done = 1;
                last;
            }
            $j++;
        }

        if ($done) {
            substr($src, $idx, $j - $idx, ' ');
            $pos = $idx;
        } else {
            last;
        }
    }

    return $src;
}

sub read_file_text {
    my ($path) = @_;
    open my $fh, '<:raw', $path or die "ERROR: cannot open $path: $!\n";
    local $/;
    my $content = <$fh>;
    close $fh;
    return defined($content) ? $content : '';
}

sub scan_crate {
    my ($crate_dir) = @_;
    my $src_dir = "$crate_dir/src";
    return (0, 0, 0) unless -d $src_dir;

    my @rs_files;
    find(
        {
            no_chdir => 1,
            wanted => sub {
                push @rs_files, $File::Find::name if -f $_ && /\.rs$/;
            },
        },
        $src_dir
    );
    @rs_files = sort @rs_files;

    my $unsafe_count = 0;
    my $static_mut_count = 0;
    my $has_forbid = 0;

    for my $file (@rs_files) {
        my $raw = read_file_text($file);
        my $clean = strip_comments_and_strings($raw);

        if ($file eq "$src_dir/lib.rs" || $file eq "$src_dir/main.rs") {
            if ($clean =~ /#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]/) {
                $has_forbid = 1;
            }
        }

        my $no_tests = strip_cfg_test_items($clean);
        while ($no_tests =~ /(?<!\br#)\bunsafe\b/g) {
            $unsafe_count++;
        }
        while ($no_tests =~ /(?<!\br#)\bstatic\s+mut\b/g) {
            $static_mut_count++;
        }
    }

    return ($unsafe_count, $static_mut_count, $has_forbid);
}

sub parse_config {
    my ($path) = @_;
    open my $fh, '<:raw', $path or die "[unsafe-budget] ERROR: cannot open config $path: $!\n";
    my %budgets;
    my %require_forbid;
    my %static_mut_budget;
    my $section = '';
    my $line_no = 0;

    while (my $line = <$fh>) {
        $line_no++;
        $line =~ s/\r?\n$//;
        $line =~ s/#.*$//;
        $line =~ s/^\s+|\s+$//g;
        next if $line eq '';

        if ($line =~ /^\[([a-zA-Z0-9_-]+)\]$/) {
            $section = $1;
            next;
        }

        if ($section eq 'budgets') {
            if ($line =~ /^"([^"]+)"\s*=\s*(\d+)$/ || $line =~ /^([a-zA-Z0-9_-]+)\s*=\s*(\d+)$/) {
                my ($k, $v) = ($1, int($2));
                die "[unsafe-budget] ERROR: duplicate budget entry '$k' at $path:$line_no\n"
                    if exists $budgets{$k};
                $budgets{$k} = $v;
                next;
            }
        } elsif ($section eq 'static_mut_budget') {
            if ($line =~ /^"([^"]+)"\s*=\s*(\d+)$/ || $line =~ /^([a-zA-Z0-9_-]+)\s*=\s*(\d+)$/) {
                my ($k, $v) = ($1, int($2));
                die "[unsafe-budget] ERROR: duplicate static_mut_budget entry '$k' at $path:$line_no\n"
                    if exists $static_mut_budget{$k};
                $static_mut_budget{$k} = $v;
                next;
            }
        } elsif ($section eq 'require_forbid') {
            if ($line =~ /^"([^"]+)"\s*=\s*(true|false)$/ || $line =~ /^([a-zA-Z0-9_-]+)\s*=\s*(true|false)$/) {
                $require_forbid{$1} = ($2 eq 'true') ? 1 : 0;
                next;
            }
        }

        die "[unsafe-budget] ERROR: invalid config line at $path:$line_no: $line\n";
    }
    close $fh;

    return (\%budgets, \%require_forbid, \%static_mut_budget);
}

sub discover_members {
    my ($repo_root) = @_;
    my %members; # crate_name => relative_path

    # 1. Read `[workspace] members` from root Cargo.toml (catches boot/, kernel/, etc.)
    my $cargo_toml = "$repo_root/Cargo.toml";
    if (-f $cargo_toml) {
        open my $cfh, '<:raw', $cargo_toml or die "[unsafe-budget] ERROR: cannot open $cargo_toml: $!\n";
        my $in_ws = 0;
        my $in_members = 0;
        while (my $line = <$cfh>) {
            $line =~ s/\r?\n$//;
            $line =~ s/#.*$//;
            if ($line =~ /^\s*\[([a-zA-Z0-9_.-]+)\]\s*$/) {
                $in_ws = ($1 eq 'workspace');
                $in_members = 0;
                next;
            }
            next unless $in_ws;
            if (!$in_members && $line =~ /^\s*members\s*=\s*\[(.*)$/) {
                $in_members = 1;
                $line = $1;
            }
            if ($in_members) {
                while ($line =~ /"([^"]+)"/g) {
                    my $rel = $1;
                    $rel =~ s{/$}{};
                    my $name = $rel;
                    $name =~ s{^.*/}{};
                    if (exists $members{$name} && $members{$name} ne $rel) {
                        die "[unsafe-budget] ERROR: duplicate crate basename '$name' ($members{$name} vs $rel)\n";
                    }
                    $members{$name} = $rel if -f "$repo_root/$rel/Cargo.toml";
                }
                if ($line =~ /\]/) {
                    $in_members = 0;
                }
            }
        }
        close $cfh;
    }

    # 2. Also scan crates/* so newly dropped crates fail closed even before Cargo.toml registration
    my $cdir = "$repo_root/crates";
    if (-d $cdir) {
        opendir my $dh, $cdir or die "[unsafe-budget] ERROR: cannot open $cdir: $!\n";
        for my $entry (sort readdir $dh) {
            next if $entry eq '.' || $entry eq '..';
            my $rel = "crates/$entry";
            next unless -d "$repo_root/$rel" && -f "$repo_root/$rel/Cargo.toml";
            if (exists $members{$entry} && $members{$entry} ne $rel) {
                die "[unsafe-budget] ERROR: duplicate crate basename '$entry' ($members{$entry} vs $rel)\n";
            }
            $members{$entry} = $rel;
        }
        closedir $dh;
    }

    return \%members;
}

my $member_paths = discover_members($root);
my @disk_crates = sort keys %$member_paths;

my %actual;
my %actual_sm;
my %forbid;
for my $c (@disk_crates) {
    my ($cnt, $sm_cnt, $has_f) = scan_crate("$root/$member_paths->{$c}");
    $actual{$c} = $cnt;
    $actual_sm{$c} = $sm_cnt;
    $forbid{$c} = $has_f;
}

if ($print_actual) {
    print "crate | actual | static_mut | forbid_unsafe_code\n";
    for my $c (@disk_crates) {
        printf "%s | %d | %d | %s\n", $c, $actual{$c}, $actual_sm{$c}, ($forbid{$c} ? 'yes' : 'no');
    }
    exit 0;
}

my ($budgets, $require_forbid, $static_mut_budget) = parse_config($config_path);
my %all_map = map { $_ => 1 } (@disk_crates, keys %$budgets, keys %$static_mut_budget);
my @all_crates = sort keys %all_map;

my @errors;

printf "%-20s | %6s | %6s | %6s | %6s | %6s\n", 'crate', 'actual', 'budget', 'forbid', 'sm_act', 'sm_bud';
print "---------------------+--------+--------+--------+--------+-------\n";

for my $c (@all_crates) {
    my $on_disk = exists $actual{$c};
    my $in_cfg  = exists $budgets->{$c};
    my $in_sm   = exists $static_mut_budget->{$c};

    if ($on_disk && !$in_cfg) {
        my $sm_bud_str = $in_sm ? $static_mut_budget->{$c} : 0;
        printf "%-20s | %6d | %6s | %6s | %6d | %6s\n", $c, $actual{$c}, 'UNREG', ($forbid{$c} ? 'yes' : 'no'), $actual_sm{$c}, $sm_bud_str;
        push @errors, "unregistered crate '$c' (actual=$actual{$c}, static_mut=$actual_sm{$c}); add it to docs/unsafe_budget.toml";
        next;
    }

    if (!$on_disk && ($in_cfg || $in_sm)) {
        my $bud_str = $in_cfg ? $budgets->{$c} : '-';
        my $sm_str  = $in_sm  ? $static_mut_budget->{$c} : '-';
        printf "%-20s | %6s | %6s | %6s | %6s | %6s\n", $c, 'MISS', $bud_str, '-', 'MISS', $sm_str;
        push @errors, "stale config entry '$c' (workspace member not found on disk)";
        next;
    }

    my $act    = $actual{$c};
    my $bud    = $budgets->{$c};
    my $sm_act = $actual_sm{$c};
    my $sm_bud = $in_sm ? $static_mut_budget->{$c} : 0;
    my $fstr   = $forbid{$c} ? 'yes' : 'no';
    printf "%-20s | %6d | %6d | %6s | %6d | %6d\n", $c, $act, $bud, $fstr, $sm_act, $sm_bud;

    if ($act > $bud) {
        push @errors, "crate '$c' exceeded unsafe budget: actual=$act > budget=$bud";
    }

    if ($sm_act > $sm_bud) {
        push @errors, "crate '$c' exceeded static_mut budget: actual=$sm_act > budget=$sm_bud";
    }

    my $must_forbid = exists $require_forbid->{$c} ? $require_forbid->{$c} : ($bud == 0 ? 1 : 0);
    if ($must_forbid && !$forbid{$c}) {
        push @errors, "crate '$c' is missing required #![forbid(unsafe_code)] in src/lib.rs or src/main.rs";
    }
}

if (@errors) {
    print STDERR "\n[unsafe-budget] FAIL:\n";
    for my $e (@errors) {
        print STDERR "  - $e\n";
    }
    exit 1;
}

print "\n[unsafe-budget] PASS: all " . scalar(@disk_crates) . " crates within unsafe and static_mut budgets.\n";
exit 0;
PERL_EOF
