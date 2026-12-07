# Panduan Setup

Cara memasang AI Video Generator di server sendiri, dari server kosong sampai studio bisa dibuka di browser. Setelah
selesai, lanjutkan ke [Panduan Pengguna](user-manual.md).

Studio ini dipakai oleh **satu Operator** (ADR-0002). Tidak ada akun lain: siapa pun yang tahu password Operator punya
akses penuh, termasuk ke API key yang dipakai untuk membayar provider.

## Isi

1. [Yang dibutuhkan](#1-yang-dibutuhkan)
2. [Memasang di VPS dengan Docker](#2-memasang-di-vps-dengan-docker)
3. [Langkah pertama di browser](#3-langkah-pertama-di-browser)
4. [Pengaturan opsional](#4-pengaturan-opsional)
5. [Update ke versi baru](#5-update-ke-versi-baru)
6. [Backup dan restore](#6-backup-dan-restore)
7. [Lupa password Operator](#7-lupa-password-operator)
8. [Log dan pemecahan masalah](#8-log-dan-pemecahan-masalah)
9. [Menjalankan tanpa Docker (development)](#9-menjalankan-tanpa-docker-development)

## 1. Yang dibutuhkan

**Server.** VPS Linux apa saja, tanpa GPU: semua AI berjalan di layanan provider, server hanya mengatur pekerjaan,
merapikan rekaman suara Operator, dan merangkai video dengan ffmpeg.

| | Minimum | Disarankan |
|---|---|---|
| CPU | 2 core | 4 core (Assembly ffmpeg lebih cepat) |
| RAM | 2 GB | 4 GB |
| Disk | 20 GB | 50 GB+ (Working Files dan Final Video) |
| OS | Linux 64-bit dengan Docker | Ubuntu 24.04 / Debian 13 |

Membangun image dari source (bukan menarik dari GHCR) butuh lebih banyak: sekitar 6 GB RAM (atau RAM + swap) dan 15 GB
disk kosong, dan memakan waktu 20–60 menit.

**Domain.** Untuk HTTPS otomatis, sebuah nama domain yang record A/AAAA-nya mengarah ke IP server, misalnya
`studio.contoh.com`. Kalau belum punya domain, pakai `sslip.io`: nama `203-0-113-10.sslip.io` otomatis mengarah ke IP
`203.0.113.10`, dan Caddy tetap bisa mendapat sertifikat Let's Encrypt untuknya.

**Port.** 80 dan 443 (TCP), dan 443/UDP untuk HTTP/3, terbuka dari internet.

HTTPS juga dibutuhkan untuk merekam suara sendiri: browser hanya mengizinkan mikrofon di halaman HTTPS (atau
`localhost`). Lewat `http://<ip-server>`, Operator hanya bisa meng-upload file rekaman.

**Claude.** Langganan Claude Pro atau Max dan sebuah laptop dengan browser, untuk membuat token langganan sekali
(lihat [langkah 3](#3-langkah-pertama-di-browser)). Atau, sebagai gantinya, API key Anthropic (ditagih per token).

**API key provider** (dimasukkan nanti lewat UI, bukan di server):

| Provider | Dipakai untuk | Wajib? |
|---|---|---|
| Anthropic (Claude) | riset Idea, Story, Publish Kit, Quality Check, hanya bila backend Claude = API key | opsional |
| fal.ai | gambar dan video (Motion Clip, Animated Still, Character Reference) | ya |
| Runware | gambar (Seedream) dan video (Seedance, Kling), saldo prabayar; model bawaan Niche baru. Cara daftar dan isi saldo: [Panduan Pengguna, Runware](user-manual.md#15-runware) | opsional, tapi dipakai Niche baru |
| ElevenLabs | suara Narrator dan Character, musik, Sound Effect, dan penyelarasan kata untuk suara yang direkam Operator sendiri (Forced Alignment, sekitar $0.20 per jam audio) | ya |
| Azure Speech (key + region) | suara Narrator dan Character gratis (tier F0, 500 ribu karakter/bulan), sebagai pilihan selain ElevenLabs | opsional |
| YouTube Data API | sinyal tren untuk riset Idea | opsional |
| Telegram (token bot) | notifikasi dan aksi Review Gate dari Telegram | opsional |

## 2. Memasang di VPS dengan Docker

Stack produksi ada di [`deploy/docker-compose.yml`](../deploy/docker-compose.yml): tiga container, yaitu `app` (UI dan
worker dalam satu proses), `db` (Postgres 16), dan `caddy` (HTTPS otomatis). Data disimpan di volume Docker, jadi aman
saat container dibuat ulang.

Semua perintah di bawah dijalankan sebagai root.

### 2.1 Pasang Docker

Di Ubuntu 24.04:

```sh
apt-get update
apt-get install -y docker.io docker-compose-v2 docker-buildx
docker compose version    # harus berhasil
```

Distro lain: ikuti <https://docs.docker.com/engine/install/>, lalu pastikan `docker compose version` berhasil.

### 2.2 Buka port

Kalau server memakai `ufw`:

```sh
ufw allow 80/tcp
ufw allow 443/tcp
ufw allow 443/udp
```

Kalau provider VPS punya firewall sendiri (security group, cloud firewall), buka port yang sama di sana.

### 2.3 Siapkan folder deploy

```sh
install -d /opt/ai-video-generator
cd /opt/ai-video-generator
# Salin dua file ini dari repository (scp, atau curl dari raw.githubusercontent.com kalau repo publik):
#   deploy/docker-compose.yml  →  /opt/ai-video-generator/docker-compose.yml
#   deploy/Caddyfile           →  /opt/ai-video-generator/Caddyfile
```

Lalu buat tiga file rahasia. Ganti `studio.contoh.com` dengan domain Anda:

```sh
cd /opt/ai-video-generator
echo "DOMAIN=studio.contoh.com" > .env
umask 077
pg_password=$(openssl rand -hex 24)
printf 'POSTGRES_PASSWORD=%s\n' "$pg_password" > db.env
printf 'DATABASE_URL=postgres://postgres:%s@db:5432/ai_video_generator\nMASTER_KEY=%s\n' \
  "$pg_password" "$(openssl rand -hex 32)" > app.env
```

| File | Isi | Keterangan |
|---|---|---|
| `.env` | `DOMAIN`, `APP_TAG` | dibaca Docker Compose |
| `db.env` | `POSTGRES_PASSWORD` | dipakai saat database pertama kali dibuat |
| `app.env` | `DATABASE_URL`, `MASTER_KEY`, dan pengaturan opsional (bagian 4) | konfigurasi aplikasi |

> **Backup `app.env` sekarang**, di tempat lain selain server (password manager, misalnya). `MASTER_KEY` di dalamnya
> mengenkripsi API key provider (ADR-0005). Kalau hilang, tidak ada video yang hilang, tetapi semua API key harus
> dimasukkan ulang. Jangan pernah menaruh `MASTER_KEY` di git atau GitHub.

### 2.4 Siapkan image aplikasi

Pilih salah satu.

**A. Tarik dari GHCR** (setelah ada rilis). Workflow `Release` mendorong image ke
`ghcr.io/underdos/ai-video-generator:X.Y.Z` setiap kali PR rilis di-merge. Selama repository privat, login dulu dengan
token *classic* yang hanya punya izin `read:packages`:

```sh
echo <token> | docker login ghcr.io -u <user-github> --password-stdin
echo "APP_TAG=0.1.0" >> /opt/ai-video-generator/.env     # versi yang mau dipasang
docker compose -f /opt/ai-video-generator/docker-compose.yml pull
```

**B. Bangun dari source** (belum ada rilis, atau ingin versi dari branch tertentu):

```sh
git clone https://github.com/underdos/ai-video-generator.git /opt/src/ai-video-generator
cd /opt/src/ai-video-generator
docker buildx build --load -t ghcr.io/underdos/ai-video-generator:0.1.0 .
echo "APP_TAG=0.1.0" >> /opt/ai-video-generator/.env
```

Pakai tag yang sama dengan `version` di `Cargo.toml`: halaman `/health` melaporkan versi itu. Dengan image hasil build
sendiri, **jangan** jalankan `docker compose pull` atau `deploy/deploy.sh`: keduanya mencoba menarik image dari GHCR.

### 2.5 Jalankan

```sh
cd /opt/ai-video-generator
docker compose up -d
docker compose ps                        # app, db, caddy: running; db: healthy
docker compose exec app curl -fsS http://127.0.0.1:3000/health
```

`/health` menjawab `"status":"ok"` dan versinya kalau aplikasi dan database sehat. Migrasi database berjalan otomatis
saat aplikasi start.

Caddy meminta sertifikat HTTPS saat pertama kali start; biasanya selesai dalam satu menit. Pantau dengan
`docker compose logs -f caddy`. Kalau gagal, cek bahwa DNS domain sudah mengarah ke server dan port 80/443 terbuka.

**Segera lanjut ke bagian 3.** Sampai password Operator dibuat, siapa pun yang membuka alamat studio bisa membuatnya.

### Deploy otomatis dari GitHub

Langkah di atas cukup untuk server yang diurus manual. Untuk deploy otomatis setiap rilis (dengan persetujuan dan
rollback otomatis), lakukan juga setup satu kali di [`docs/deploy.md`](deploy.md): environment `production`, secret SSH,
user `deploy`, dan akses GHCR.

## 3. Langkah pertama di browser

1. Buka `https://<domain-anda>`. Studio membuka halaman setup.
2. Buat password Operator: minimal 12 karakter, ketik dua kali. Anda langsung masuk.
3. Masukkan API key provider (fal.ai dan ElevenLabs wajib; Anthropic, Azure Speech, dan YouTube opsional). Niche baru
   membuat still dan Motion Clip dengan Runware, jadi tambahkan juga akun Runware di **Pengaturan → API Keys** (lihat
   [Panduan Pengguna, Runware](user-manual.md#15-runware)). Azure Speech
   juga butuh region resource-nya, misalnya `southeastasia`. Setiap key dicek ke provider-nya sebelum disimpan, lalu
   disimpan terenkripsi dengan `MASTER_KEY`.
4. Hubungkan Claude di **Pengaturan → Claude**. Backend bawaan adalah **Langganan (Claude CLI)**:
   1. Di laptop Anda (bukan di server), pasang Claude Code (<https://code.claude.com/docs>) lalu jalankan
      `claude setup-token`.
   2. Login dengan akun Claude Pro/Max di browser yang terbuka. Terminal menampilkan token yang berlaku 1 tahun.
   3. Tempel token itu di **Pengaturan → Claude** dan klik **Tes & Simpan**. Studio mengetesnya dengan satu panggilan
      kecil ke Claude, lalu menyimpannya terenkripsi dengan `MASTER_KEY`. Sesudahnya hanya 4 karakter terakhir yang
      tampil.

   Server tidak perlu login apa pun: CLI `claude` sudah ada di image Docker dan menerima token dari studio di setiap
   panggilan. Panggilan lewat langganan dihitung $0 terhadap Video Budget dan Monthly Spending Limit; perkiraan harga
   API-nya hanya ditampilkan sebagai info. Kalau kuota langganan habis, Production dijeda dan lanjut sendiri setelah
   reset, tanpa pindah ke API key. Lebih suka ditagih per token? Pilih **API key** di tab yang sama dan isi baris
   Anthropic di **Pengaturan → API Keys** (lihat [ADR-0007](adr/0007-claude-through-the-subscription-cli.md)).
5. Opsional: hubungkan Telegram di **Pengaturan → Telegram**.

Setelah itu buat Niche pertama. Semua langkahnya ada di [Panduan Pengguna](user-manual.md), termasuk
[Claude lewat langganan](user-manual.md#10-claude-lewat-langganan) dan pengaturan termurah di
[Mode hemat](user-manual.md#11-mode-hemat).

Lima kali salah password berturut-turut mengunci login selama 15 menit, termasuk untuk password yang benar.

## 4. Pengaturan opsional

Tambahkan ke `app.env`, lalu `docker compose up -d` (Compose membuat ulang container `app` dengan nilai baru).

| Variabel | Default | Arti |
|---|---|---|
| `RETRY_MAX_ATTEMPTS` | `5` | Berapa kali sebuah langkah dicoba, total, saat provider gagal sementara (timeout, rate limit, gangguan). Setelah itu Production gagal dan bisa diulang dari langkah itu. |
| `RETRY_BACKOFF_SECONDS` | `10` | Jeda sebelum percobaan ulang pertama; berlipat dua tiap kali, maksimal 10 menit. |
| `WORKING_FILES_RETENTION_DAYS` | `14` | Berapa hari Working Files disimpan setelah Final Video jadi (1–365). Final Video dan Publish Kit disimpan selamanya. |
| `PROVIDER_CONCURRENCY_ANTHROPIC` | `4` | Maksimal panggilan bersamaan ke Claude, lewat langganan maupun API key (1–32). |
| `CLAUDE_BIN` | `claude` (image: `/usr/local/bin/claude`) | CLI Claude Code untuk backend langganan. Hanya diubah saat menjalankan tanpa Docker. |
| `PROVIDER_CONCURRENCY_FAL` | `4` | Sama, untuk fal.ai. |
| `PROVIDER_CONCURRENCY_GOOGLE` | `2` | Sama, untuk Google Gemini. |
| `PROVIDER_CONCURRENCY_RUNWARE` | `2` | Sama, untuk Runware. |
| `PROVIDER_CONCURRENCY_ELEVENLABS` | `2` | Sama, untuk ElevenLabs. Turunkan kalau paket ElevenLabs Anda membatasi request bersamaan. |
| `PROVIDER_CONCURRENCY_YOUTUBE` | `2` | Sama, untuk YouTube Data API. |
| `PROVIDER_CONCURRENCY_AZURE` | `1` | Sama, untuk Azure Speech. Tier gratis (F0) juga dibatasi 20 permintaan per menit; aplikasi menjaga batas itu sendiri. |
| `RUST_LOG` | `info` | Detail log, misalnya `debug` atau `info,studio=debug`. |

`DATABASE_URL` dan `MASTER_KEY` (64 karakter hex) wajib. Jangan ganti `MASTER_KEY` setelah API key dimasukkan: key lama
tidak bisa dibaca lagi dan harus dimasukkan ulang.

### Library musik

Niche bisa mengambil Background Music dari folder musik di server (tab **Gaya & Suara**, kartu Background Music),
sebagai cadangan musik AI atau sebagai sumber utama. Di Docker, folder itu harus di-mount ke container `app`. Simpan
mount-nya di `docker-compose.override.yml`, yang dibaca Compose otomatis dan tidak tertimpa saat `docker-compose.yml`
diperbarui:

```sh
cd /opt/ai-video-generator
mkdir -p music/horror/tegang music/horror/sedih     # satu sub-folder per mood
cat > docker-compose.override.yml <<'EOF'
services:
  app:
    volumes:
      - ./music:/music:ro
EOF
docker compose up -d
```

Taruh file mp3, wav, m4a, aac, ogg, opus, atau flac di sub-folder mood, pastikan bisa dibaca semua user
(`chmod -R a+rX music`), lalu isi **Folder musik di server** di Niche dengan path di dalam container, misalnya
`/music/horror`. File baru langsung terbaca tanpa restart. Sumber musik yang aman dipakai (Pixabay Music, CC0) dan
catatan Content ID YouTube ada di [Mode hemat](user-manual.md#113-background-music-dari-library-lokal).

### Memisahkan UI dan worker

Secara default satu container menjalankan keduanya. Untuk memisahkannya, buat dua service
dari image yang sama dengan `command: serve` dan `command: work`. Healthcheck image hanya berlaku untuk `serve`;
matikan (`healthcheck: disable: true`) di service `work`.

## 5. Update ke versi baru

**Dengan deploy otomatis** ([`docs/deploy.md`](deploy.md)): merge PR rilis dari release-please, lalu setujui deploy di
GitHub Actions. Skrip deploy menarik image baru, mengecek `/health`, dan kembali ke versi sebelumnya kalau gagal.

**Manual dengan image GHCR:**

```sh
cd /opt/ai-video-generator
DEPLOY_DIR=/opt/ai-video-generator bash /path/ke/repo/deploy/deploy.sh 0.2.0
```

**Manual dengan image hasil build sendiri:**

```sh
cd /opt/src/ai-video-generator && git pull
docker buildx build --load -t ghcr.io/underdos/ai-video-generator:0.2.0 .
cd /opt/ai-video-generator
sed -i 's/^APP_TAG=.*/APP_TAG=0.2.0/' .env
docker compose up -d
```

Kalau rilis baru mengubah `deploy/docker-compose.yml` atau `deploy/Caddyfile`, salin ulang ke `/opt/ai-video-generator`
sebelum update. Production yang sedang berjalan saat update dilanjutkan otomatis setelah worker hidup lagi (paling lambat
setelah lease job 10 menit habis).

## 6. Backup dan restore

Ada tiga hal yang perlu di-backup:

| Apa | Isi | Cara |
|---|---|---|
| Database | Niche, Production, Idea Backlog, catatan biaya, API key terenkripsi | `pg_dump` (di bawah) |
| Volume `appdata` | Final Video, Publish Kit, Working Files | salin volume |
| `app.env` | `MASTER_KEY` | simpan sekali di tempat aman, terpisah dari backup database |

**Backup:**

```sh
cd /opt/ai-video-generator
mkdir -p /root/backup
docker compose exec -T db pg_dump -U postgres -Fc ai_video_generator > /root/backup/db-$(date +%F).dump
docker run --rm -v ai-video-generator_appdata:/data:ro -v /root/backup:/backup debian:trixie-slim \
  tar -czf /backup/appdata-$(date +%F).tar.gz -C /data .
```

Nama volume diawali nama folder (`ai-video-generator_`); cek dengan `docker volume ls`. Pindahkan file backup keluar dari
server.

**Restore** ke server baru (setelah bagian 2 selesai, dengan `app.env` yang sama):

```sh
cd /opt/ai-video-generator
docker compose up -d db
docker compose exec -T db pg_restore -U postgres -d ai_video_generator --clean --if-exists < db-2026-12-05.dump
docker run --rm -v ai-video-generator_appdata:/data -v "$PWD":/backup debian:trixie-slim \
  tar -xzf /backup/appdata-2026-12-05.tar.gz -C /data
docker compose up -d
```

Kalau volume `appdata` dibuat oleh `docker run` sebelum container `app` pernah jalan, sesuaikan pemiliknya:
`docker compose run --rm --user root --entrypoint chown app -R app:app /app/data`.

## 7. Lupa password Operator

Password yang masih diingat diganti dari studio sendiri, di **Pengaturan → Password**
(lihat [Panduan Pengguna](user-manual.md#91-mengganti-password-pengaturanpassword)). Bagian ini untuk password yang
terlupa.

Tidak ada reset lewat email (tidak ada akun lain). Reset dari server dengan perintah `reset-password` di container
`app`: perintah ini menghapus password lama dan semua sesi yang sedang masuk, lalu setup wizard terbuka lagi.

```sh
cd /opt/ai-video-generator
docker compose exec app ai-video-generator reset-password
```

Perintah ini bertanya dulu; ketik `ya` lalu Enter untuk lanjut (jawaban lain membatalkan). Untuk skrip, tambahkan
`--yes` agar tidak bertanya. Setelah selesai, perintah menulis berapa sesi yang diakhiri dan bahwa `/setup` terbuka
lagi. Kalau database tidak bisa dihubungi, perintah berhenti dengan pesan galat dan kode keluar bukan nol, dan password
tidak diubah: pastikan container `db` jalan (`docker compose ps`) lalu ulangi.

Segera buka `https://<domain-anda>/setup` dan buat password baru: sampai itu dilakukan, siapa pun yang membuka studio
bisa membuatnya. API key, Niche, dan video tidak terpengaruh.

Kalau login terkunci karena terlalu banyak percobaan salah, cukup tunggu 15 menit. `reset-password` juga membuka
kunci itu, karena kunci disimpan bersama password.

## 8. Log dan pemecahan masalah

```sh
cd /opt/ai-video-generator
docker compose ps
docker compose logs -f app       # aplikasi dan worker
docker compose logs -f caddy     # HTTPS dan proxy
docker compose exec app curl -fsS http://127.0.0.1:3000/health
```

| Gejala | Penyebab dan solusi |
|---|---|
| `app` restart terus, log `DATABASE_URL must be set` | `app.env` tidak ada atau salah nama variabel. |
| Log menyebut `MASTER_KEY` | Harus tepat 64 karakter hex. Buat dengan `openssl rand -hex 32`. |
| `APP_TAG` error saat `docker compose up` | Tambahkan `APP_TAG=<versi>` ke `.env`. |
| `pull access denied` untuk ghcr.io | Belum `docker login ghcr.io`, atau image dibangun sendiri (jangan `pull`). |
| Browser: sertifikat tidak valid / tidak bisa terhubung | DNS belum mengarah ke server, port 80/443 tertutup, atau batas Let's Encrypt. Lihat `docker compose logs caddy`. |
| Log Caddy: `Timeout during connect (likely firewall problem)` | Let's Encrypt tidak bisa menjangkau port 80/443. Kalau `ufw` sudah mengizinkan, yang memblokir hampir pasti firewall di panel provider VPS (misalnya Cloud Firewall di Akamai/Linode, security group di AWS). Buka TCP 80, TCP 443, dan UDP 443 di sana. Caddy mencoba lagi sendiri; tidak perlu restart. |
| `/health` menjawab 503 | Database tidak sehat: `docker compose logs db`. |
| API key ditolak saat disimpan | Key salah, atau (ElevenLabs) key dibatasi hanya untuk speech; studio butuh key yang juga bisa musik dan Sound Effect. |
| Production berstatus **Dijeda · kuota Claude, lanjut pukul HH:MM** | Kuota langganan Claude habis. Production lanjut sendiri pada jam itu (WIB); tidak perlu apa-apa. Status token ada di **Pengaturan → Claude**. |
| Token Claude ditolak saat disimpan, atau Production gagal dengan "Claude rejected the subscription token" | Token salah, sudah dicabut, atau kedaluwarsa (berlaku 1 tahun). Jalankan lagi `claude setup-token` di laptop dan tempel token baru di **Pengaturan → Claude**. |
| Production gagal dengan "Azure Speech refused the Line (403)" | Kuota gratis Azure (F0) bulan ini habis. Tunggu bulan berikutnya lalu **Coba lagi**, atau pakai suara ElevenLabs. Pesan "refused the key (401)" berarti key atau region salah. |
| Production gagal dengan "the Claude Code CLI is not installed" | Hanya tanpa Docker: atur `CLAUDE_BIN` ke path `claude`, atau pilih **API key** di **Pengaturan → Claude**. |
| Production berstatus **Dijeda · batas** | Monthly Spending Limit tercapai. Naikkan di halaman **Pengeluaran**, atau tunggu bulan berikutnya. |
| Tombol rekam di teleprompter menampilkan "Browser ini tidak bisa merekam di halaman ini" | Studio dibuka tanpa HTTPS (misalnya `http://<ip-server>`). Buka lewat `https://<domain-anda>`, atau lewat tunnel SSH ke `localhost` (di bawah). Upload file tetap bisa tanpa HTTPS. |
| Take selalu bertanda **Timing perkiraan** | Penyelarasan kata ElevenLabs gagal: cari `a take could not be aligned` di `docker compose logs app`. Biasanya key ElevenLabs bermasalah atau Monthly Spending Limit tercapai. Suara tetap dipakai; hanya waktu Captions yang diperkirakan (lihat [Panduan Pengguna](user-manual.md#127-arti-timing-perkiraan)). |
| Disk penuh | Turunkan `WORKING_FILES_RETENTION_DAYS`, atau hapus image lama dengan `docker image prune -a`. |

**Membuka studio tanpa HTTPS publik.** Selama domain atau port belum siap, studio bisa dibuka lewat tunnel SSH. Tambahkan
ke service `app` di `docker-compose.override.yml`:

```yaml
    ports:
      - "127.0.0.1:3000:3000"   # hanya dari server itu sendiri
```

lalu `docker compose up -d`, dan dari komputer Anda jalankan `ssh -L 3000:127.0.0.1:3000 root@<ip-server>` dan buka
<http://localhost:3000>. Karena alamatnya `localhost`, browser tetap mengizinkan mikrofon untuk merekam suara sendiri.

## 9. Menjalankan tanpa Docker (development)

Untuk mengembangkan kode, lihat bagian *Development* di [`README.md`](../README.md). Singkatnya: Rust (versi di
`rust-toolchain.toml`), [cargo-leptos](https://github.com/leptos-rs/cargo-leptos) 0.3.11, Postgres 16, dan ffmpeg, lalu

```sh
cargo leptos build --release
DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/ai_video_generator \
MASTER_KEY=$(openssl rand -hex 32) target/release/ai-video-generator
```

dan buka <http://localhost:3000>. Atau, untuk mencoba cepat dengan Docker tanpa domain:
`export MASTER_KEY=$(openssl rand -hex 32) && docker compose up --build` di root repository, lalu buka
<http://localhost:3000>.
