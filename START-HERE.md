# Mulai dari sini

Paket ini untuk root repo AllYouCanCrawl. Repo tujuan harus milikmu atau repo yang memang kamu kelola. Jangan menaruhnya di clone RAE, Spider atau MDM.

## Jika repo sudah berisi fondasi

Tidak perlu menyalin ZIP lagi. Siapkan Python 3.10+ dan Rust stable dengan rustfmt serta Clippy. Dari root clone, jalankan `cargo fetch --locked`, lalu `python tools/dev/verify.py`. Ikuti [konfigurasi GitHub](docs/GITHUB.md) sebelum mengirim PR. Lanjutkan dari tugas pertama yang belum selesai di [roadmap](ROADMAP.md).

## Pemasangan satu kali di repo baru

1. Pakai repo GitHub yang sudah punya branch main. Untuk repo baru, centang **Add a README file** saat membuatnya, lalu clone. Di Windows siapkan Git, Python 3.10+, GitHub CLI dan Rust stable dengan rustfmt serta clippy untuk PR Rust pertama.
2. Buka folder clone di Codex. Letakkan ZIP satu tingkat di atas folder clone, sejajar dengan folder tersebut. Jika kamu sudah punya AGENTS.md, README.md atau workflow, minta Codex menggabungkan isinya dan mempertahankan perubahan lama.
3. Cek `gh auth status`. Bila perlu, login melalui `gh auth login`. Di GitHub aktifkan Actions dan **Allow squash merging**. Pengaturan lanjutan ada di [docs/GITHUB.md](docs/GITHUB.md).
4. Berikan instruksi berikut di Codex. Ganti lokasi ZIP sesuai tempat penyimpananmu.

```text
Pasang paket AllYouCanCrawl dari ../AllYouCanCrawl-Starter.zip ke root repo ini.
Pastikan origin mengarah ke repo AYCC saya, main sudah ada, dan worktree bersih.
Baca AGENTS.md dari paket. Buat branch chore/project-foundation dari origin/main
sebelum menyalin isi folder AllYouCanCrawl dari ZIP, termasuk .github dan .gitignore.
Pastikan AGENTS.md berada tepat di root repo. Pertahankan isi lama
yang masih relevan. Untuk PR ini kerjakan fondasi saja, tanpa menulis crawler.
Jalankan python tools/dev/verify.py. Buat folder .aycc dan isi .aycc/pr.md
dari .github/PULL_REQUEST_TEMPLATE.md dengan hasil sebenarnya.
Stage file terkait, commit, push, buka PR, tunggu CI, lalu squash merge ke main
dengan python tools/dev/flow.py ship "chore: set up project foundation". Jangan melewati syarat review. Laporkan URL PR dan SHA di main.
```

Setelah PR fondasi masuk main, jadikan **aycc-verify** check wajib untuk main jika fitur proteksi tersedia. Sebaiknya mulai sesi Codex baru di root repo agar AGENTS.md terbaca sejak awal.

## Instruksi untuk mulai coding

```text
Baca AGENTS.md dan ROADMAP.md. Kerjakan P01 saja sampai merged.
Gunakan branch yang tercantum di roadmap. Jalankan tes lokal, review diff,
commit, push, buat PR, pantau CI dan squash merge ketika semua syarat terpenuhi.
Laporkan hasil sebenarnya. Jangan mulai P02 dalam PR ini.
```

## Instruksi untuk beberapa fitur berturut-turut

```text
Lanjutkan P02 sampai P04 sesuai ROADMAP.md. Satu fitur satu branch dan satu PR.
Mulai setiap branch dari origin/main terbaru setelah PR sebelumnya terkonfirmasi
merged. Perbaiki CI merah pada branch yang sama. Jangan membuat hasil tes palsu,
melewati review wajib atau mengaktifkan akses baru. Jika ada kendala eksternal,
laporkan nomor PR dan langkah yang masih tertunda.
```

Panduan ini mengarahkan sesi Codex yang sedang berjalan. Setelah sesi berakhir tidak ada bot yang terus bekerja di latar belakang.
