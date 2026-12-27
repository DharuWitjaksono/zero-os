# Repository Administration & Status Lifecycle

**Purpose:** menetapkan aturan administrasi yang mencegah snapshot stale, klaim CI yang salah atribusi, branch yatim, dan merge sebelum gate review terpenuhi.

## 1. Source of truth

Gunakan urutan otoritas berikut:

1. **Merged `main`** adalah sumber kode dan kontrak yang berlaku.
2. **Master Blueprint** adalah ringkasan status tahap yang relatif stabil. Ubah hanya ketika status tahap atau keputusan arsitektur berubah.
3. **Tracker tahap** menyimpan detail pekerjaan dan acceptance criteria.
4. **Repository Status Snapshot** adalah catatan observasi GitHub pada tanggal tertentu, bukan dashboard live.
5. **GitHub API / halaman PR dan Actions** adalah sumber otoritatif untuk status live: head branch, review, checks, mergeability, dan workflow terbaru.

Jangan gunakan snapshot lama untuk menyatakan status PR/CI saat ini. Snapshot harus menyebut tanggal observasi dan SHA yang diamati.

## 2. CI attribution gate

Sebuah hasil CI hanya boleh dilekatkan pada PR atau commit bila seluruh syarat berikut cocok:

- Workflow run memiliki `head_sha` yang sama persis dengan head PR/commit yang sedang dibahas.
- Event run dicatat (`pull_request` atau `push`); keduanya bukan bukti yang saling menggantikan.
- Jumlah dan nama required checks diperiksa, bukan hanya status ringkasan.
- Untuk klaim post-merge, run harus berupa event `push` pada merge commit `main` yang tepat.
- CI hijau membuktikan workflow yang dijalankan lulus; CI tidak otomatis membuktikan kebenaran semantik, audit selesai, atau runtime evidence yang tidak dijalankan.

Jangan menyalin nomor run dari snapshot terdahulu ke PR head baru.

## 3. Pull-request merge gate

Sebelum merge, catat dan periksa secara terpisah:

1. PR state dan target branch.
2. Exact head SHA yang diaudit.
3. Changed-file scope dan diff stat.
4. Required checks pada exact head.
5. Review status dan unresolved review threads.
6. Apakah branch sudah sinkron dengan `main` terbaru.
7. Persetujuan eksplisit untuk merge bila proses proyek mensyaratkannya.

`mergeable=true` bukan pengganti review. PR dengan branch yang tertinggal dari `main` harus disinkronkan dan CI diulang pada head baru sebelum merge.

Setelah merge, catat merge commit. Lalu periksa post-merge `push` workflow secara terpisah; jangan menyamakan PR CI dengan post-merge CI.

## 4. Snapshot lifecycle — cegah self-referential churn

Masalah lama berasal dari snapshot yang diwajibkan selalu mencerminkan commit `main` dan nomor CI terbaru. Memperbarui snapshot sendiri menghasilkan commit baru, sehingga nilai "current main SHA" di dalam snapshot langsung menjadi nilai sebelum snapshot tersebut. Aturan itu membuat dokumen terus tertinggal dan memicu pembaruan berulang.

Aturan baru:

- Snapshot adalah **dated checkpoint**, bukan live status file.
- Simpan `main SHA at observation`, PR head SHA, CI run ID, event, dan hasil untuk membuktikan apa yang diamati.
- Refresh pada milestone yang bermakna (misalnya closeout tahap atau audit repository), bukan pada setiap push atau transisi job.
- Jangan menyebut nilai di snapshot sebagai keadaan live setelah tanggal observasi.
- Untuk keputusan operasional, query GitHub lagi dan cocokkan `head_sha`.
- Master Blueprint tidak boleh memuat nomor CI, hash PR head, atau status branch yang cepat berubah.

Dengan demikian tidak ada kebutuhan untuk membuat commit status baru setiap kali CI selesai.

## 5. Branch lifecycle

At the observed repository settings, `delete_branch_on_merge=false` and `allow_update_branch=false`. This is the direct administrative cause of merged source branches remaining after merge and of PR branches not receiving an automatic base-branch update. Enable `delete_branch_on_merge` if automatic cleanup is desired; enable `allow_update_branch` if maintainers should be able to update PR branches from the GitHub UI. These are repository-level settings and must be changed by an account with repository administration access.

- `main` tidak boleh dihapus atau di-force-push.
- Branch PR aktif dipertahankan sampai PR diselesaikan.
- Setelah PR merged dan merge commit terverifikasi, hapus branch sumber untuk mengurangi branch yatim.
- PR yang ditutup tanpa merge tidak dihapus otomatis; pertahankan sampai diputuskan sebagai arsip atau dibuang.
- Jangan menghapus branch berdasarkan nama atau usia saja. Cocokkan nama branch dengan PR dan status merge terlebih dahulu.
- Setelah penghapusan remote, jalankan `git fetch --prune` di clone lokal.

Daftar branch yatim yang teridentifikasi pada checkpoint terakhir ada di `docs/REPO_STATUS_SNAPSHOT.md`.

## 6. Main ruleset dan review policy

Ruleset `protect-main` harus tetap aktif dan memeriksa tujuh required contexts dari workflow RG-01. Status ruleset dan kebijakan review harus diperiksa terpisah.

Perlu diperhatikan: konfigurasi yang terbaca pada checkpoint ini mewajibkan tujuh status checks, tetapi `required_approving_review_count` bernilai `0`. Artinya, workflow CI diwajibkan, tetapi approval reviewer tidak diwajibkan oleh ruleset tersebut. Bila proyek menghendaki minimal satu approval, aturan itu harus diubah pada konfigurasi repository, bukan diasumsikan sudah berlaku.

## 7. Batas klaim

- `HOST-TESTED` bukan bukti QEMU loader, Ring 3, atau bare-metal.
- CI RG-01 yang hijau bukan bukti bahwa PE loader sudah berjalan.
- Commit perbaikan yang ada di branch bukan bukti bahwa temuan sudah ditinjau atau diterima.
- PDF tidak disebut reproducible sebelum skrip render, Lua filter, versi Pandoc yang dipatok, dan perintah build tersedia di repository.
