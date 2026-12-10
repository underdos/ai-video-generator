# Panduan Pengguna AI Video Studio

Panduan ini untuk **Operator**: satu orang yang menjalankan studio, mengatur Niche, dan menjawab Review Gate. Anda tidak
perlu tahu soal kode atau server. Cara memasang studio di server ada di [Panduan Setup](setup.md).

Istilah seperti Niche, Production, Story, atau Review Gate sengaja ditulis dalam bahasa Inggris, sama seperti di layar
studio. Artinya ada di [Daftar istilah](#daftar-istilah) di akhir panduan.

## Isi

1. [Apa ini](#1-apa-ini)
2. [Pertama kali masuk](#2-pertama-kali-masuk)
3. [Membuat Niche](#3-membuat-niche)
4. [Membuat Production](#4-membuat-production)
5. [Biaya](#5-biaya)
6. [Hasil: Final Video dan Publish Kit](#6-hasil-final-video-dan-publish-kit)
7. [Telegram](#7-telegram)
8. [Kalau ada masalah](#8-kalau-ada-masalah)
9. [Akun](#9-akun)
10. [Claude lewat langganan](#10-claude-lewat-langganan)
11. [Mode hemat](#11-mode-hemat)
12. [Merekam suara sendiri](#12-merekam-suara-sendiri)
13. [Provider Account: beberapa akun per provider](#13-provider-account-beberapa-akun-per-provider)
14. [Google Gemini](#14-google-gemini)
15. [Runware](#15-runware)
16. [LLM Custom: model bahasa Anda sendiri](#16-llm-custom-model-bahasa-anda-sendiri)
17. [Coded Scenes: visual tanpa biaya dari Claude](#17-coded-scenes-visual-tanpa-biaya-dari-claude)
18. [Daftar istilah](#daftar-istilah)

---

## 1. Apa ini

AI Video Studio membuat video pendek dari awal sampai akhir. Anda menentukan arah konten (sebuah **Niche**), lalu studio
mencari Idea yang sedang tren, menulis Story, membuat suara, gambar, video, musik, dan Captions, lalu menggabungkannya
menjadi **Final Video** 1080p 30fps dalam format 9:16 atau 16:9. Setiap Final Video datang dengan **Publish Kit** (judul,
deskripsi, hashtag, thumbnail) yang siap Anda upload sendiri ke YouTube, TikTok, atau Instagram. Studio tidak meng-upload
apa pun secara otomatis.

Anda bisa berhenti di tiga titik untuk memeriksa hasil (**Review Gate**), atau membiarkan studio berjalan sendiri dengan
**Autopilot**.

### Alur satu Production

| # | Langkah | Nama di layar | Yang terjadi |
|---|---|---|---|
| 1 | Idea | Idea / Riset tren | Studio meriset tren dan mengusulkan 5 Idea, atau memakai Idea yang Anda tulis sendiri. |
| 2 | Idea Gate | Idea Gate | Anda memilih satu Idea (hanya untuk Idea hasil riset). |
| 3 | Story | Menulis Story | Claude menulis Story: hook, Scene, dan setiap Line. |
| 4 | Story Gate | Story Gate | Anda menyetujui, mengedit, meminta revisi, atau menolak Story. |
| 5 | Recording Gate | Rekaman | Hanya kalau ada Line bersuara **Suara saya**: Anda merekam Line itu sendiri (lihat [bagian 12](#12-merekam-suara-sendiri)). Tanpa Line seperti itu, langkah ini langsung lewat. |
| 6 | Voices | Suara | Setiap Line lain disuarakan. Panjang tiap Scene mengikuti panjang suaranya. |
| 7 | Storyboard | Storyboard | Character Reference dan satu still per Scene dibuat. |
| 8 | Storyboard Gate | Storyboard Gate | Anda memeriksa still dan suara tiap Scene, lalu menyetujui. |
| 9 | Visuals | Visual Scene | Tiap Scene dibuat menjadi Motion Clip atau Animated Still, dengan Quality Check. |
| 10 | Music + Sound Effects | Background Music | Background Music dan Sound Effect dibuat. |
| 11 | Assembly | Penggabungan | Visual, suara, musik, Sound Effect, dan Captions digabung menjadi Final Video. |
| 12 | Publish Kit | Publish Kit | Judul, deskripsi, hashtag, dan pilihan thumbnail dibuat. |

Paling banyak **2 Production berjalan bersamaan**. Production berikutnya menunggu giliran dengan status **Antre**.
Production yang sedang menunggu di Review Gate tidak memakai giliran.

### Menu utama

Menu di sisi kiri:

| Menu | Alamat | Isi |
|---|---|---|
| **Produksi** | `/` | Daftar semua Production dan ringkasan bulan ini. |
| **Niche** | `/niche` | Daftar Niche dan pengaturannya. |
| **Cadangan Ide** | `/cadangan-ide` | Idea Backlog: Idea hasil riset yang belum dipakai. |
| **Pengeluaran** | `/pengeluaran` | Biaya bulan ini dan Monthly Spending Limit. |
| **Pengaturan** | `/pengaturan` | API key provider, Telegram, Password, dan backend Claude. |

Di bawah menu ada meter **Bulan ini** yang menunjukkan berapa persen Monthly Spending Limit sudah terpakai, dan
**Keluar** untuk mengakhiri sesi di browser itu (lihat [bagian 9.2](#92-keluar)).

---

## 2. Pertama kali masuk

### 2.1 Membuat password Operator

Saat studio baru dipasang, alamat studio langsung membuka halaman setup (`/setup`).

1. Di halaman **Buat password Operator**, isi **Password** (minimal 12 karakter).
2. Isi lagi di **Ulangi password**. Meter **Kekuatan** menunjukkan seberapa kuat password Anda.
3. Klik **Lanjut ke API Keys**.

Password disimpan sebagai hash, bukan teks asli. Lakukan langkah ini segera setelah studio dipasang: sebelum password
dibuat, siapa pun yang membuka alamat studio bisa membuatnya.

### 2.2 Memasukkan API key provider

Langkah kedua setup (`/setup/api-keys`) berjudul **Hubungkan provider AI**. Studio memakai layanan AI berbayar milik
Anda sendiri, jadi setiap provider butuh API key.

| Provider (di layar) | Dipakai untuk | Wajib? | Tempat membuat key |
|---|---|---|---|
| **Anthropic (Claude)** | Riset, Story, Publish Kit, Quality Check, hanya kalau backend Claude = **API key** | Tidak | console.anthropic.com, menu API Keys |
| **fal.ai** | Gambar & video generatif | Ya | fal.ai, halaman dashboard bagian Keys |
| **Google Gemini** | Gambar (Nano Banana 2) dan video (Omni Flash), dibayar dari kredit Google AI Pro $10/bulan | Tidak | aistudio.google.com, menu API keys (lihat [bagian 14](#14-google-gemini)) |
| **Runware** | Gambar (Seedream) dan video (Seedance, Kling), saldo prabayar. Model bawaan Niche baru | Tidak | runware.ai, menu API Keys di dashboard (lihat [bagian 15](#15-runware)) |
| **ElevenLabs** | Suara, musik, sound effect, dan penyelarasan kata untuk suara yang Anda rekam sendiri | Ya | elevenlabs.io, menu API Keys di akun Anda |
| **Azure Speech** | Suara gratis (tier F0, 500 ribu karakter per bulan) | Tidak | portal.azure.com: buat resource **Speech** dengan pricing tier **Free F0**, lalu buka **Keys and Endpoint** |
| **YouTube Data API** | Sinyal tren | Tidak | Google Cloud Console (console.cloud.google.com): aktifkan YouTube Data API v3, lalu buat API key |

Secara bawaan Claude berjalan lewat langganan Claude Anda, bukan lewat API key Anthropic. Token langganan diisi di tab
**Claude**, bukan di sini (lihat [bagian 10](#10-claude-lewat-langganan)). Isi baris Anthropic hanya kalau Anda memilih
backend **API key**.

Untuk setiap provider:

1. Kalau kolom key belum terbuka, klik **Isi** di baris provider.
2. Tempel key di kolom **Tempel API key…**.
3. Klik **Tes & Simpan**.

Studio langsung mengetes key ke provider-nya:

- Kalau benar, muncul pesan "Key … valid dan tersimpan (terenkripsi)." dan badge **Valid**.
- Kalau ditolak, key tidak disimpan. Periksa lagi key-nya, lalu simpan ulang.
- Kalau provider tidak bisa dihubungi, key juga belum disimpan. Coba lagi nanti.

Key ElevenLabs harus boleh dipakai untuk suara, musik, dan Sound Effect. Key yang dibatasi hanya untuk suara akan
ditolak.

Azure Speech butuh key dan **Region** resource Speech-nya, misalnya `southeastasia` (huruf kecil, tanpa spasi, sama
seperti di halaman Keys and Endpoint). Region tampil di judul baris setelah tersimpan, misalnya "Azure Speech ·
southeastasia". Key dari region lain akan ditolak.

Key disimpan terenkripsi dengan master key server. Setelah tersimpan, key hanya tampil tersamar (misalnya `••••••••a1b2`)
dan tidak bisa dibaca lagi dari layar. Setiap key yang disimpan di setup menjadi Provider Account bernama **Utama** dan
langsung aktif. Akun lain untuk provider yang sama bisa ditambahkan nanti di Pengaturan (lihat
[bagian 13](#13-provider-account-beberapa-akun-per-provider)).

Niche baru memakai model Runware (Seedream 5.5 dan Seedance 1.0 Pro Fast), jadi tambahkan juga akun Runware, atau ganti
model Niche ke fal.ai. Cara mendaftar dan mengisi saldo Runware ada di [bagian 15](#15-runware).

Tombol **Selesai** baru aktif setelah kedua key wajib (fal.ai dan ElevenLabs) valid. Tanpa key YouTube, riset tren
tetap berjalan, hanya tanpa sumber YouTube. Tanpa key Azure, hanya suara ElevenLabs yang bisa dipilih.

Key bisa diubah kapan saja di **Pengaturan**, tab **API Keys** (`/pengaturan`). Di sana setiap provider bisa menyimpan
beberapa akun (lihat [bagian 13](#13-provider-account-beberapa-akun-per-provider)). Token bot Telegram diisi di tab
**Telegram** (lihat [bagian 7](#7-telegram)).

Key, token, dan password hanya diisi di layar Pengaturan (atau setup) studio, tidak di file atau server.

Setelah setup selesai, hubungkan Claude di **Pengaturan**, tab **Claude** (lihat
[bagian 10](#10-claude-lewat-langganan)). Tanpa token langganan (atau API key Anthropic dengan backend API key), langkah
yang memakai Claude, seperti riset dan menulis Story, akan gagal.

### 2.3 Masuk

Halaman **Masuk** (`/login`) hanya meminta **Password**. Setelah masuk, Anda tetap masuk di browser itu selama 30 hari.

Kalau password salah 5 kali berturut-turut, login dikunci 15 menit. Cara mengganti password, keluar, dan memulihkan
password yang terlupa ada di [bagian 9](#9-akun).

---

## 3. Membuat Niche

Niche adalah arah konten: topik, bahasa, gaya visual, suara, dan pengaturan default yang dipakai setiap Idea dan Story di
dalamnya. Setiap Production selalu dibuat di dalam satu Niche.

1. Buka menu **Niche** (`/niche`).
2. Klik **Buat Niche** (`/niche/baru`).
3. Isi tab **Umum**, lalu klik **Simpan**.

Tab lain baru bisa dibuka setelah Niche disimpan. Alamat Niche adalah `/niche/<nomor>`. Setiap tab punya tombol **Simpan**
sendiri, dan perubahan berlaku untuk Production berikutnya, bukan yang sedang berjalan.

### 3.1 Tab Umum (`/niche/<nomor>`)

**Identitas & Arah Konten**

| Kolom | Isi |
|---|---|
| **Nama Niche** | Nama untuk Anda sendiri. Wajib. |
| **Arah konten** | Arah konten dalam kalimat bebas, misalnya "kisah horor urban legend Indonesia". Dipakai di setiap riset dan Story. Wajib. |
| **Bahasa** | **Bahasa Indonesia** atau **English**. Riset, Story, suara, dan Captions memakai bahasa ini. |
| **Story Template** | Urutan beat yang diikuti setiap Story (lihat di bawah). |

**Story Template** default: Hook (3 detik pertama), Build, Payoff, lalu CTA (opsional). Anda bisa:

- mengubah nama dan keterangan tiap beat,
- menggeser urutan beat (seret, atau tombol panah atas/bawah),
- menandai beat sebagai **opsional** (penulis boleh melewatinya),
- menambah beat dengan **Tambah beat**, atau menghapusnya.

Kalau template sudah diubah, pilih **Kembalikan ke default: …** di kolom Story Template untuk kembali ke template awal.

**Format default**

| Kolom | Isi |
|---|---|
| **Rasio** | **9:16 Vertikal** (Shorts, Reels, TikTok) atau **16:9 Horizontal** (YouTube biasa). |
| **Durasi target** | 15 detik sampai 3 menit, per 5 detik. Hasil akhir boleh meleset ±10%. Di bawahnya tampil perkiraan Word Budget (jumlah kata Story). |

Format bisa diubah untuk satu Production saja (lihat [bagian 4.1](#41-produksi-baru)).

**Content Rules**

Tiga aturan selalu berlaku untuk semua Niche:

- Tidak menggambarkan orang nyata yang bisa dikenali.
- Tidak memakai karakter atau merek berhak cipta.
- Klaim faktual wajib bersumber di Trend Evidence.

Di **Daftar hindari**, tambahkan topik yang tidak boleh muncul di Niche ini. Ketik topik, lalu tekan Enter atau koma.

**Ringkasan** dan **Video Budget (USD)**

Kotak Ringkasan menampilkan rasio, durasi, bahasa, dan Video Budget. **Video Budget (USD)** adalah batas biaya satu
Production (default $3.00). Lihat [bagian 5](#5-biaya).

### 3.2 Tab Gaya & Suara (`/niche/<nomor>/gaya-suara`)

**Gaya visual**: dipakai untuk Character Reference, still Storyboard, dan Motion Clip.

| Kolom | Isi |
|---|---|
| Preset gaya | **Sinematik Gelap**, **Ilustrasi Cat Air**, **Anime Noir**, atau **Foto Dokumenter**. Klik salah satu. |
| **Model gambar** | Model untuk still dan still dengan Character. Niche baru memakai **FLUX.2 Dev**. |
| **Model video (Motion Clip)** | Model untuk Motion Clip. Niche baru memakai **Seedance 1.0 Pro Fast**. Pilih **Tanpa Motion Clip · Animated Still saja** kalau semua Scene cukup berupa Animated Still. |

Kedua daftar dikelompokkan per provider. Judul kelompok menyebut akun yang sedang aktif, misalnya "fal.ai · akun aktif:
Utama" atau "Google Gemini · akun aktif: Pribadi". Biaya model ditagih ke akun itu. Setiap pilihan menampilkan perkiraan
biaya, misalnya "FLUX.2 Dev · ≈$0.29/video" atau "Seedance 1.0 Pro Fast · ≈$0.11/klip 5 dtk":

- Model gambar: perkiraan untuk 10 still, 3 di antaranya dengan Character.
- Model video: perkiraan per klip 5 detik.

Di bawah daftar ada satu baris keterangan model terpilih, misalnya "Still biasa · Character lewat Seedream 4.5 Edit".

| Kelompok | Model gambar | Model video |
|---|---|---|
| **fal.ai** | **FLUX.2 Dev**, **FLUX 1.1 Pro**, **FLUX 1.1 Pro Ultra**, **FLUX.1 Dev**, **FLUX.1 Schnell** (paling murah, kualitas terendah). Still dengan Character selalu dibuat oleh Seedream 4.5 Edit, apa pun model gambarnya. | **Seedance 1.0 Pro Fast** (720p, klip 2–12 detik), **Kling 2.1 Standard**, **Kling 2.1 Pro** (klip 5 atau 10 detik), **Hailuo 02 Standard** (klip 6 atau 10 detik). |
| **Google Gemini** | **Nano Banana 2** (1K) dan **Nano Banana 2 · hemat** (0.5K, di-upscale ke 1080×1920). Still dengan Character juga dibuat oleh Nano Banana 2, dengan paling banyak 4 Character Reference. | **Omni Flash 360p** dan **Omni Flash 720p**. Klip dibuat sepanjang Scene, dibulatkan ke atas ke detik penuh, 3–15 detik. |

Provider yang belum punya akun tersimpan tetap tampil, tetapi pilihannya tidak bisa dipilih dan judul kelompoknya berbunyi
"Tambahkan akun di Pengaturan → API Keys". Model yang dipilih menentukan provider-nya: Niche dengan Nano Banana 2 dan Omni
Flash tidak butuh akun fal.ai sama sekali. Niche yang sudah ada sebelum Google ditambahkan tetap memakai model pilihannya.
Cara menyiapkan Google ada di [bagian 14](#14-google-gemini).

**Suara Narator**: pilih penyedia dan suaranya sekaligus. Suara dikelompokkan per penyedia, dan hanya suara untuk bahasa
Niche yang tampil:

| Kelompok | Isi |
|---|---|
| **ElevenLabs · Berbayar** | Suara di akun ElevenLabs Anda. Kalau kosong, tambahkan suara dari Voice Library ke akun ElevenLabs Anda dulu. |
| **Azure Speech · Gratis F0** | Suara neural Azure. Untuk Bahasa Indonesia saat ini hanya ada dua: **Gadis** (perempuan) dan **Ardi** (laki-laki). |
| **Suara saya · Rekaman** | **Suara saya (rekaman)**: suara Anda sendiri. Anda merekam setiap Line Narrator di Recording Gate, dan Production berhenti di sana sampai semuanya terekam. Lihat [bagian 12](#12-merekam-suara-sendiri). |

Penyedia yang key-nya belum disimpan bertanda "Belum tersedia · simpan key … dulu". Klik tombol putar untuk mendengar
contoh suara (Suara saya tidak punya contoh suara). Contoh suara Azure dibuat saat pertama kali diputar, jadi butuh
beberapa detik. Penyedia ikut tersimpan bersama suaranya, jadi Niche yang berbeda boleh memakai penyedia yang berbeda.

Suara Azure punya durasi per kata seperti ElevenLabs, jadi panjang Scene, toleransi durasi ±10%, dan Captions bekerja
sama persis. Biayanya $0 selama masih dalam kuota gratis (lihat [bagian 11](#11-mode-hemat)).

**Captions**: teks per kata yang dibakar ke video, mengikuti suara.

- **Aktifkan Captions**: disarankan untuk 9:16, karena banyak penonton menonton tanpa suara.
- **Gaya Captions**: **Bold Pop**, **Minimal**, atau **Karaoke**.

**Quality Check**: Claude (atau LLM Custom, lihat [bagian 16.5](#165-memindahkan-quality-check-ke-llm-custom)) memeriksa setiap visual Scene, apakah sesuai deskripsinya dan bebas cacat yang terlihat (tangan
rusak, teks kacau, dan sejenisnya).

- **Aktifkan Quality Check**: nyalakan atau matikan. Mematikannya menghemat biaya.
- **Maks percobaan Motion Clip**: 1 sampai 5 kali (default 3).

Cara kerjanya:

1. Motion Clip yang gagal dibuat ulang, sampai batas percobaan.
2. Kalau tetap gagal, atau Video Budget tidak cukup untuk percobaan lagi, Scene itu di-Downgrade menjadi Animated Still.
3. Animated Still juga diperiksa. Kalau gagal, Production dijeda dan Anda yang memutuskan (lihat
   [bagian 4.7](#47-jeda-quality-check)). Jeda ini tetap terjadi meski Autopilot aktif.

**Background Music (folder musik)**: folder library musik di server, dipakai sebagai cadangan atau sumber utama musik.

1. Klik **Pilih folder** (atau **Ganti folder**).
2. Isi **Folder musik di server** dengan path lengkap, misalnya `/music/horror`.
3. Klik **Periksa**. Studio menghitung track dan mood yang ditemukan.

Setiap sub-folder adalah satu mood, misalnya `tegang/` dan `sedih/`. Format yang dibaca: mp3, wav, m4a, aac, ogg, opus,
flac. Studio memilih track yang mood-nya paling cocok dengan Story. Folder harus ada di server dan bisa dibaca oleh
studio. Cara menaruh file musik di server ada di [Panduan Setup](setup.md#library-musik).

### 3.3 Tab Review Gate (`/niche/<nomor>/review-gate`)

Setiap gate bisa diatur **Manual** (Production berhenti dan menunggu Anda) atau **Autopilot** (gate menyetujui sendiri).

| Gate | Manual | Autopilot |
|---|---|---|
| **Idea Gate** | Anda memilih Idea dari hasil riset. | Idea dengan skor tertinggi dipilih otomatis. |
| **Story Gate** | Anda me-review, mengedit, atau meminta revisi Story. | Story disetujui otomatis hanya kalau tidak melanggar Content Rules dan semua klaim faktual punya sumber. Kalau tidak, Production tetap menunggu Anda. |
| **Storyboard Gate** | Anda memeriksa still per Scene sebelum visual mahal dibuat. | Storyboard disetujui otomatis, juga kalau ada Scene yang di-Downgrade. Disarankan tetap Manual untuk Niche yang memakai Motion Clip. |

Autopilot tetap berhenti untuk keputusan biaya dan untuk jeda Quality Check. **Recording Gate** tidak ada di tab ini:
gate itu hanya muncul kalau ada Line bersuara **Suara saya**, dan selalu menunggu Anda karena hanya Anda yang bisa
merekam suara Anda (lihat [bagian 12](#12-merekam-suara-sendiri)).

**Riset & Cadangan Ide**

| Kolom | Isi |
|---|---|
| **Idea per riset** | Tetap 5. |
| **Kedaluwarsa Cadangan Ide (hari)** | 1 sampai 30 hari (default 7). Berapa lama Idea yang tidak dipilih tetap ada di Idea Backlog. Untuk Niche yang cepat basi, pakai 2–3 hari. |
| **Ambang Novelty minimum** | 0 sampai 100. Idea dengan Novelty di bawah angka ini dibuang karena terlalu mirip video lama Niche ini. |

### 3.4 Tab Characters (`/niche/<nomor>/characters`)

Di sini Anda membuat **Recurring Character**: tokoh tetap Niche yang tampil dan bersuara sama di setiap video. Character
lain dibuat baru oleh penulis untuk setiap Story. Character tidak di-lip-sync.

1. Klik **Tambah Recurring Character**.
2. Isi **Nama** (misalnya "Mbah Sarmi").
3. Isi **Penampilan (untuk Character Reference)**: usia, wajah, rambut, pakaian, ciri khas.
4. Isi **Peran & sifat**: perannya di setiap cerita dan cara bicaranya.
5. Pilih **Suara**. Daftarnya dikelompokkan per penyedia (ElevenLabs, Azure Speech, dan Suara saya), sama seperti Suara
   Narator. Setiap Recurring Character di satu Niche harus punya suara yang berbeda, jadi hanya satu Recurring Character
   yang bisa memakai **Suara saya**. Line Character itu Anda rekam sendiri (lihat
   [bagian 12](#12-merekam-suara-sendiri)).
6. Klik **Simpan Character**.

Setelah disimpan, studio membuat **Character Reference** (gambar acuan) dengan fal.ai. Ini memakan biaya kecil. Gambar ini
dipakai di setiap Scene agar wajah dan pakaian tokoh konsisten. Untuk Character Reference Anda bisa:

- klik **Buat ulang** untuk membuat gambar baru,
- klik **Unggah gambar** untuk memakai gambar sendiri (PNG, JPEG, atau WebP, paling besar 10 MB).

Untuk menghapus, pilih Character, klik **Hapus**, lalu **Ya, hapus Character**.

Penulis memakai Recurring Character kalau nama tokoh di Story sama dengan namanya. Character baru di sebuah Story
otomatis mendapat suara yang berbeda dari Narrator dan dari Character lain, dari penyedia yang sama dengan Suara Narator
Niche (Azure kalau Narrator memakai Azure, selain itu ElevenLabs). Character baru tidak pernah mendapat **Suara saya**;
kalau Narrator memakai Suara saya, Character baru mendapat suara ElevenLabs. Kalau Character lebih banyak dari suara
yang tersedia, beberapa Character memakai suara yang sama. Ini mudah terjadi dengan Azure berbahasa Indonesia, yang
hanya punya dua suara.

### 3.5 Tab Jadwal (`/niche/<nomor>/jadwal`)

Schedule membuat Production baru secara otomatis, misalnya satu video setiap hari jam 06:00.

| Kolom | Isi |
|---|---|
| **Jadwal aktif** | Nyalakan untuk mengaktifkan Schedule. |
| **Hari** | Pilih hari: Sen, Sel, Rab, Kam, Jum, Sab, Min. Minimal satu. |
| **Jam mulai** | Format JJ:MM, dalam **WIB (Asia/Jakarta)**. |
| **Video per hari** | 1 sampai 5. |

Bagian **Berikutnya** menampilkan beberapa jadwal mendatang. Ada juga pengingat sampai mana Production terjadwal akan
berjalan, sesuai pengaturan Review Gate:

| Pengaturan Review Gate | Production terjadwal… |
|---|---|
| Semua di Autopilot | berjalan sendiri dari riset sampai Final Video. |
| Idea & Story Gate di Autopilot | berjalan sampai Storyboard Gate, lalu menunggu Anda. |
| Hanya Idea Gate di Autopilot | berjalan sampai Story Gate, lalu menunggu Anda. |
| Idea Gate Manual | meriset tren, lalu menunggu Anda memilih Idea. |

Yang perlu diketahui:

- Production terjadwal selalu dimulai dengan riset tren, memakai Format dan Video Budget default Niche.
- Kalau Narrator atau sebuah Recurring Character Niche memakai **Suara saya**, Production terjadwal selalu berhenti di
  Recording Gate setelah Story disetujui, meski semua gate di Autopilot.
- Menyimpan Schedule tidak menjalankan jadwal yang jamnya sudah lewat.
- Kalau server mati beberapa waktu, setelah hidup lagi hanya jadwal terakhir yang terlewat yang dijalankan. Jadwal lain
  yang terlewat tidak dikejar.
- Saat Monthly Spending Limit tercapai, jadwal dilewati (tidak diganti kemudian).
- Kalau sudah ada 2 Production berjalan, Production terjadwal masuk antrean.

### 3.6 Tab Musik & SFX (`/niche/<nomor>/musik`)

**Sumber Background Music**

| Pilihan | Artinya |
|---|---|
| **Generate AI, library sebagai cadangan** | Musik dibuat oleh ElevenLabs Music sesuai mood Story. Kalau gagal, studio memakai track dari folder library. Perkiraan biayanya tampil di pilihan ini. |
| **Hanya generate AI** | Kalau pembuatan musik gagal, Production berhenti di langkah musik (bisa dicoba lagi). |
| **Hanya library lokal** | Selalu memakai track dari folder library, tanpa biaya. Folder harus sudah diatur di tab Gaya & Suara. |

**Volume musik saat Line diucapkan**: seberapa jauh musik dikecilkan setiap kali ada Line yang diucapkan, dari −6 dB
sampai −30 dB (default −18 dB). **Pratinjau timeline** menunjukkan efeknya.

**Sound Effect**: suara pendek bukan ucapan, misalnya pintu berderit, di momen tertentu dalam Scene.

- **Aktifkan Sound Effect**: kalau aktif, penulis menandai momen yang butuh Sound Effect dan studio membuatnya dengan
  ElevenLabs. Perkiraan biaya per efek tampil di sini.
- Sound Effect tidak mengecilkan musik. Hanya Line yang mengecilkan musik.

Di sebelah kanan ada **Pratinjau musik terakhir** dan **Contoh dari Story terakhir** dari Production terakhir Niche ini.

---

## 4. Membuat Production

Production adalah pembuatan satu Final Video dari satu Idea.

### 4.1 Produksi Baru

1. Di halaman **Produksi** (`/`), klik **Produksi Baru**. Jendela **Produksi Baru** terbuka (`/produksi/baru`).
2. Pilih **Sumber Idea**:
   - **Ide sendiri**: tulis Idea Anda di kolom **Idea**. Production langsung ke Story, tanpa Idea Gate.
   - **Riset tren**: Claude membaca berita, diskusi terkini, dan YouTube, lalu mengusulkan 5 Idea dengan Trend Evidence.
     Anda memilih di Idea Gate.
3. Pilih **Niche**.
4. (Opsional) Untuk mengubah Format hanya untuk Production ini, klik **Ubah** di kotak **Format (default dari Niche)**:

   | Kolom | Isi |
   |---|---|
   | **Aspect ratio** | **9:16 Vertikal** atau **16:9 Horizontal**. |
   | **Durasi target** | 15 detik sampai 3 menit. |
   | **Video Budget (USD)** | Video Budget untuk Production ini saja. |
   | **Suara Narator** | Suara Narrator untuk Production ini saja, dari ElevenLabs, Azure Speech, atau **Suara saya** (Anda rekam sendiri). **Default Niche** memakai suara Niche. |

   Klik **Selesai**. Pengaturan Niche tidak berubah.
5. (Opsional) Nyalakan **Dry Run** untuk mencoba tanpa biaya (lihat di bawah).
6. Klik **Mulai Produksi** (Ide sendiri) atau **Mulai Riset** (Riset tren).

Anda langsung dibawa ke halaman Production. Klik **Batal** untuk menutup jendela tanpa memulai apa pun.

**Dry Run**: Production yang memakai provider stand-in dan tidak mengeluarkan biaya sama sekali. Visualnya placeholder,
suaranya sintetis lokal, videonya berwarna polos. Semua langkah dan semua Review Gate berjalan seperti Production asli.
Pakai Dry Run untuk mencoba konfigurasi Niche baru. Dry Run tetap berjalan meski Monthly Spending Limit tercapai. Di
daftar Production, statusnya diberi tanda "· Dry Run".

### 4.2 Halaman Produksi (daftar)

Halaman **Produksi** (`/`) menampilkan:

- kotak ringkasan: **Berjalan**, **Menunggu review**, **Selesai bulan ini**, **Pengeluaran bulan ini**;
- filter status: **Semua**, **Berjalan**, **Menunggu review**, **Selesai**, **Gagal**;
- filter **Niche**, untuk melihat Production satu Niche saja, termasuk video lama yang sudah selesai;
- daftar Production dengan status dan persentase kemajuan.

| Status | Artinya |
|---|---|
| **Antre** | Menunggu giliran (sudah ada 2 Production berjalan). |
| **Berjalan** | Sedang dikerjakan. |
| **Idea Gate**, **Story Gate**, **Recording Gate**, **Storyboard Gate** | Menunggu jawaban Anda di gate itu. Di Recording Gate, Production menunggu rekaman suara Anda. |
| **Selesai** | Final Video siap. |
| **Gagal** | Berhenti karena error. Bisa dicoba lagi. |
| **Ditolak** | Anda menolak semua Idea atau menolak Story. |
| **Dibatalkan** | Anda membatalkan Production. |
| **Dijeda · batas** | Ditahan karena Monthly Spending Limit tercapai. |
| **Dijeda · kuota Claude, lanjut pukul HH:MM** | Kuota langganan Claude habis. Lanjut sendiri pada jam itu (WIB). Lihat [bagian 10.3](#103-saat-kuota-langganan-habis). |

### 4.3 Mengikuti kemajuan (`/produksi/<nomor>`)

Halaman Production diperbarui sendiri tanpa perlu di-refresh.

- **Kartu sekarang**: langkah yang sedang berjalan, persentase, dan thumbnail Scene. Tanda **LIVE** muncul saat
  Production berjalan.
- **Pipeline**: semua langkah dengan statusnya (selesai, berjalan, menunggu review, gagal, belum dimulai).
- **Aktivitas**: log semua kejadian, termasuk persetujuan Autopilot.
- Kolom kanan: Niche, Format, waktu mulai, dan **Video Budget** (terpakai / batas).

Saat ada yang perlu Anda kerjakan, halaman ini menampilkan tombolnya:

| Tombol | Kapan muncul |
|---|---|
| **Lihat riset tren** | Saat riset sedang berjalan. |
| **Buka Idea Gate** | Saat menunggu di Idea Gate. |
| **Buka Story Gate** | Saat menunggu di Story Gate. |
| **Lihat revisi Story** | Saat Story sedang direvisi. |
| **Buka Recording Gate** | Saat menunggu rekaman suara Anda di Recording Gate. |
| **Buka Storyboard Gate** | Saat menunggu di Storyboard Gate. |
| **Buka Final Video & Publish Kit** | Saat Production selesai. |

Jam di halaman Production ditulis dalam UTC (WIB = UTC + 7 jam).

### 4.4 Idea Gate (`/produksi/<nomor>/ide`)

Hanya untuk Production dengan **Riset tren**. Selama riset berjalan (biasanya 1–2 menit), halaman menampilkan sumber yang
sedang dibaca: pencarian web, YouTube, lalu penilaian. Sumber yang gagal ditandai **Dilewati**, dan riset tetap jalan
dengan sumber lain.

Setelah selesai, tampil sampai 5 Idea, diurutkan dari skor tertinggi. Setiap Idea punya:

- skor total (/100) dan tiga nilai: **Tren**, **Cocok Niche**, **Novelty**;
- **Trend Evidence**: link sumber dan alasan kenapa Idea ini sedang tren.

Idea yang terlalu mirip video lama Niche ini sudah dibuang sebelum ditampilkan.

| Tindakan | Hasilnya |
|---|---|
| **Pilih Ide Ini** | Production lanjut ke Story dengan Idea ini. Idea lain masuk Idea Backlog. |
| **Edit** | Ubah **Judul Idea** dan **Sudut cerita**, lalu **Simpan**. Setelah itu klik **Pilih Ide Ini**. |
| **Riset ulang dengan arahan** | Tulis **Arahan untuk riset berikutnya (opsional)**, lalu klik **Riset ulang**. Kelima Idea ini ditolak dan tidak akan diusulkan lagi. |
| **Tolak semua** | Konfirmasi dengan **Tolak & hentikan**. Production berhenti dengan status Ditolak. Untuk Idea lain, pakai Riset ulang. |

### 4.5 Story Gate (`/produksi/<nomor>/story`)

Story ditampilkan per Scene. Setiap Scene punya deskripsi visual dan Line yang diucapkan, masing-masing dengan nama
pembicaranya (Narrator atau Character). Di atasnya ada jumlah kata dibanding Word Budget, perkiraan durasi, dan jumlah
Scene.

Panel samping:

- **Pemeran**: Narrator, Recurring Character, dan Character baru beserta suaranya. Hanya muncul kalau ada Character yang
  berbicara.
- **Pemeriksaan otomatis**: **Word Budget**, **Story Template**, **Content Rules**, **Klaim faktual**. Statusnya
  "lolos", "perlu dicek", "tidak ada", atau "belum".
- **Biaya sejauh ini**.

Mengedit langsung:

- Klik teks Line atau deskripsi Scene, lalu ubah. Perubahan tersimpan sendiri ("Perubahan Story disimpan").
- Geser Scene untuk mengubah urutan: seret dari pegangannya, atau pakai panah atas/bawah.
- Line dan deskripsi Scene tidak boleh kosong.
- Di bawah setiap Line ada **catatan pembacaan** dari Claude: nada, penekanan, atau jeda, misalnya "pelan, berbisik,
  jeda sebelum kata terakhir". Klik untuk mengubahnya, atau kosongkan untuk menghapusnya. Catatan paling panjang 120
  karakter; yang lebih panjang dipotong di batas kata dengan "…". Catatan ini panduan untuk Anda saat merekam suara
  sendiri; suara ElevenLabs dan Azure tidak membacanya. Seperti mengedit Line, mengubah catatan saja juga membuat hasil
  **Content Rules** dan **Klaim faktual** diberi tanda "· sebelum diedit".

Keputusan:

| Tindakan | Hasilnya |
|---|---|
| **Setujui & lanjut ke Suara** | Semua Line langsung disuarakan. Kalau ada Line bersuara **Suara saya**, Production berhenti dulu di Recording Gate sampai Anda merekamnya (lihat [bagian 12](#12-merekam-suara-sendiri)). |
| **Minta revisi** + **Minta Revisi** | Tulis apa yang perlu diubah (misalnya "Hook-nya kurang nendang"), lalu klik **Minta Revisi**. Claude menulis ulang, biasanya kurang dari 30 detik. Halaman diperbarui sendiri. Klik **Batalkan** di kotak "Feedback terkirim" untuk membatalkan revisi. |
| **Tolak** | Production berhenti dengan status Ditolak, tanpa biaya tambahan. |

Setelah disetujui, studio menyuarakan setiap Line. Kalau total durasi suara meleset lebih dari ±10% dari target, Story
dipendekkan atau dipanjangkan otomatis (paling banyak 2 kali) dan hanya Line yang berubah yang disuarakan ulang.
Penyesuaian ini tidak dilakukan kalau Story punya Line **Suara saya**, karena menulis ulang Story akan membuang rekaman
Anda. Durasinya Anda periksa sendiri di Recording Gate.

### 4.6 Storyboard Gate (`/produksi/<nomor>/storyboard`)

Storyboard Gate hanya bisa dijawab di web, tidak dari Telegram.

Bagian atas menampilkan **Durasi suara**, **Visual** (berapa Motion Clip dan berapa Still), **Perkiraan biaya**, dan
**Sisa budget**. Klik **Putar semua** untuk mendengar seluruh suara berurutan.

**Character References**: kalau ada Character yang berbicara, gambar acuannya tampil di sini.

- Recurring Character bertanda **Recurring · terkunci**: gambarnya dari Niche dan tidak bisa diubah di sini.
- Character baru bertanda **Baru · bisa diulang**: klik **Ulangi referensi** untuk membuat gambar baru. Still dari setiap
  Scene yang menampilkan Character itu ikut dibuat ulang.

**Setiap Scene** tampil sebagai satu still, dengan pemutar suara Scene itu dan perkiraan biayanya.

| Tindakan | Hasilnya |
|---|---|
| **Jadikan Motion Clip · ~$…** | Scene akan dibuat sebagai Motion Clip (video dari model video). |
| **Jadikan Animated Still** | Scene akan dibuat sebagai Animated Still (gambar dengan gerak kamera), lebih murah. |
| Tombol **…** → **Ulangi still Scene N** | Tulis **Arahan (opsional)**, lalu klik **Ulangi · ~$…**. Hanya still Scene ini yang dibuat ulang. |
| **Setujui Storyboard** | Visual final mulai dibuat. |

Pilihan Motion Clip butuh model video di tab Gaya & Suara. Tunggu sampai still dan Character Reference yang sedang dibuat
ulang selesai sebelum menyetujui.

Kalau perkiraan biaya melebihi Video Budget, studio otomatis men-Downgrade Scene yang paling tidak penting menjadi
Animated Still (lihat [bagian 5.2](#52-downgrade)). Pemberitahuannya tampil di halaman ini, dan **Lihat rincian** membuka
rincian biaya.

### 4.7 Jeda Quality Check

Kalau Quality Check aktif dan sebuah Animated Still gagal, Production dijeda dengan badge **Dijeda · QC**. Ini juga
terjadi saat Autopilot aktif. Di halaman Production muncul kotak "Scene N gagal Quality Check, juga sebagai Animated
Still" dengan temuan terakhirnya:

| Tindakan | Hasilnya |
|---|---|
| **Buat ulang still** | Still Scene itu dibuat ulang dan diperiksa lagi. |
| **Pakai apa adanya** | Scene dipakai seperti sekarang, Production lanjut. |
| **Batalkan Produksi** | Production berhenti. Biaya yang sudah terpakai tidak kembali. |

Kotak **Quality Check per Scene** di halaman Production menunjukkan hasil pemeriksaan setiap Scene.

### 4.8 Idea Backlog (`/cadangan-ide`)

Idea hasil riset yang tidak dipilih di Idea Gate disimpan di **Cadangan Ide**. Setiap Idea kedaluwarsa setelah jumlah
hari yang diatur di tab Review Gate Niche-nya.

- Kolom: **IDEA**, **SKOR**, **KEDALUWARSA** (sisa waktu). Idea dengan sisa waktu terbanyak ada di atas.
- Filter Niche ada di bagian atas.
- **Produksi**: memulai Production dari Idea ini dengan Format dan Video Budget default Niche. Riset dan Idea Gate
  dilewati. Production ini bukan Dry Run.
- **Buang**: menghapus Idea dari cadangan.
- **Riset Sekarang**: membuka Produksi Baru dengan pilihan Riset tren.

Idea yang sudah kedaluwarsa tetap tampil (abu-abu) selama 7 hari, tetapi tidak bisa diproduksi lagi.

---

## 5. Biaya

Setiap panggilan ke provider berbayar dicatat per Production, per Niche, dan per bulan. Biaya dihitung dalam dolar AS.

### 5.1 Video Budget

Video Budget adalah batas biaya satu Production. Default-nya diatur di tab Umum Niche, dan bisa diubah per Production di
Produksi Baru. Video Budget menentukan berapa Scene yang bisa menjadi Motion Clip (mahal). Sisanya menjadi Animated Still
(murah).

Sebelum Motion Clip pertama dibuat, studio menghitung perkiraan biaya: Motion Clip yang direncanakan ditambah Background
Music yang akan dibuat. Perkiraan ini tampil di Storyboard Gate.

### 5.2 Downgrade

Kalau perkiraan melebihi Video Budget, studio men-Downgrade Motion Clip menjadi Animated Still, mulai dari Scene yang
paling tidak penting, sampai biayanya muat. Hook dan payoff dipertahankan paling lama. Scene yang Anda pilih sendiri di
Storyboard Gate diturunkan paling akhir.

Downgrade juga terjadi saat sebuah Motion Clip terus gagal Quality Check.

### 5.3 Jeda keputusan biaya

Kalau semua Scene sudah Animated Still dan perkiraan masih melebihi Video Budget, Production dijeda dengan badge
**Dijeda · biaya** dan langkah **Keputusan biaya**. Jeda ini selalu terjadi, meski Autopilot aktif.

Di halaman Production muncul kotak **Video Budget tidak cukup, bahkan setelah Downgrade** dengan **Perkiraan total**,
**Video Budget**, **Sudah terpakai**, dan **Motion Clip tersisa**. Pilih satu opsi, lalu klik tombol konfirmasi di
bawahnya:

| Opsi | Tombol konfirmasi | Hasilnya |
|---|---|---|
| **Naikkan budget untuk Produksi ini saja** | **Lanjutkan dengan $…** | Video Budget Production ini dinaikkan ke perkiraan, dibulatkan ke atas ke kelipatan $0.50. Default Niche tidak berubah. Production lanjut. |
| **Kembali ke Story Gate dan persingkat** | **Kembali ke Story Gate** | Production kembali ke Story Gate. Persingkat Story di sana (edit atau minta revisi). Suara dan Storyboard dibuat ulang setelah Story disetujui lagi. |
| **Batalkan Produksi** | **Batalkan Produksi** | Production berhenti dengan status Dibatalkan. Biaya yang sudah terpakai tidak kembali. |

Tombol **Batalkan Produksi** juga ada di kolom kanan selama jeda ini.

### 5.4 Monthly Spending Limit

Monthly Spending Limit adalah batas biaya semua Niche dalam satu bulan kalender (default $150). Atur di halaman
**Pengeluaran**: isi **Batas per bulan (USD)**, lalu klik **Simpan batas**.

Saat batas tercapai:

- Semua Production asli berhenti sebelum panggilan berbayar berikutnya, dengan badge **Dijeda · batas**. Halaman
  Produksi menampilkan "Monthly Spending Limit tercapai — semua produksi dihentikan" dengan link **Naikkan batas**.
- Schedule dilewati.
- Dry Run tetap berjalan.
- Dengan Claude lewat langganan, langkah yang hanya memakai Claude (dan YouTube, yang gratis) tetap berjalan karena
  biayanya $0: riset Idea, Story, dan Publish Kit. Production baru berhenti di langkah berbayar berikutnya.
- Production yang ditahan berjalan lagi dengan sendirinya setelah batas dinaikkan atau bulan berganti. Tidak ada yang
  hilang.

Panggilan yang sudah berjalan tetap diselesaikan, jadi total bulan ini bisa sedikit melewati batas.

Production yang ditahan setelah Story Gate berhenti di langkah **Rekaman**, juga kalau tidak punya Line Suara saya.
Take yang Anda simpan di Recording Gate saat batas sudah tercapai tetap dipakai, tetapi tidak diselaraskan dan diberi
tanda **Timing perkiraan** (lihat [bagian 12.7](#127-arti-timing-perkiraan)).

Bulan dihitung dalam UTC, jadi bulan baru dimulai jam 07:00 WIB tanggal 1.

### 5.5 Halaman Pengeluaran (`/pengeluaran`)

| Bagian | Isi |
|---|---|
| **Bulan ini · …** | Total bulan ini dari Monthly Spending Limit, tanda **Peringatan di 80%**, dan **Proyeksi akhir bulan**. |
| **Per Niche** | Biaya tiap Niche dan jumlah videonya bulan ini. |
| **Per provider** | Biaya per provider: Anthropic, fal.ai, Google Gemini, ElevenLabs, YouTube Data API, ditambah **Azure Speech · suara (gratis F0)** dan **Claude langganan · $0, estimasi di Pengaturan** kalau dipakai. Keduanya selalu $0. |
| **Monthly Spending Limit** | Tempat mengubah batas. |
| **Produksi bulan ini** | Production termahal bulan ini: **PRODUKSI**, **TERPAKAI** (dari Video Budget), dan **DOWNGRADE** (berapa Scene di-Downgrade). |

Rincian biaya per langkah untuk satu Production ada di halaman Final Video (**Total biaya**).

Biaya Google Gemini selalu dicatat dengan harga daftar Google, juga saat kredit Google AI Pro $10 yang membayarnya. Jadi
Video Budget dan Monthly Spending Limit tetap berhati-hati, dan angka di halaman ini bisa lebih besar dari tagihan
Google yang sebenarnya. Sisa kredit $10 tidak bisa dibaca studio: periksa di Google Cloud (lihat
[bagian 14.2](#142-memeriksa-kredit-10-di-google-cloud)).

---

## 6. Hasil: Final Video dan Publish Kit

### 6.1 Halaman Final Video (`/produksi/<nomor>/final`)

Saat Production selesai, klik **Buka Final Video & Publish Kit** di halaman Production.

- **Putar Final Video** di pemutar.
- Kotak **Final Video siap** merangkum durasi, resolusi (1080×1920 atau 1920×1080), 30fps, Captions (kalau aktif), dan
  Background Music yang dikecilkan saat Line diucapkan.

**Publish Kit**

| Bagian | Isi |
|---|---|
| **JUDUL** | Judul video, dengan tombol **Salin judul**. |
| **DESKRIPSI** | Deskripsi video, dengan tombol **Salin deskripsi**. |
| **HASHTAG** | Hashtag, dengan tombol **Salin hashtag**. |
| **THUMBNAIL** | Tiga pilihan thumbnail dari still Scene. Klik satu untuk memilihnya. |

**Salin semua** menyalin seluruh Publish Kit sekaligus. Tombol salin butuh studio dibuka lewat HTTPS.

Kotak **Jangan lupa label konten AI** mengingatkan: saat upload, centang "Altered or synthetic content" (YouTube) atau
"AI-generated" (TikTok, Instagram).

### 6.2 Mengunduh

- **Unduh MP4** di kanan atas mengunduh Final Video.
- Bagian **Unduhan** berisi file Final Video (MP4), thumbnail yang dipilih, dan Publish Kit (file teks berisi judul,
  deskripsi, hashtag, dan pengingat label AI).

Upload video, judul, deskripsi, hashtag, dan thumbnail ini sendiri ke platform tujuan.

**Total biaya** menunjukkan biaya Production ini per langkah.

### 6.3 Membuka ulang Final Video (`/produksi/<nomor>/buka-ulang`)

Untuk perbaikan kecil, Anda tidak perlu membuat Production baru. Klik **Buka ulang** di halaman Final Video. Di bawah
**Apa yang ingin diubah?**, centang satu atau beberapa perubahan:

| Perubahan | Isi |
|---|---|
| **Ganti Background Music** | Musik baru dibuat (atau diambil dari library, sesuai pengaturan Niche). |
| **Ulangi visual Scene** | Pilih **Scene**, isi **Arahan**. Visual Scene itu dibuat ulang. Untuk Production Coded, **Arahan** adalah instruksi revisi untuk Claude ([bagian 17.6](#176-membuka-ulang-production-coded)). |
| **Edit satu Line** | Pilih **Line**, isi **Teks baru**. Line itu disuarakan ulang, dan durasi Scene menyesuaikan suara baru. Line bersuara **Suara saya** tidak disuarakan TTS: Production kembali ke Recording Gate dan Anda merekam ulang Line itu saja, tanpa biaya suara. Line bersuara Azure juga gratis. |
| **Ubah gaya Captions** | Pilih **Gaya Captions**. Gratis. Tidak tersedia kalau Niche tidak memakai Captions. |

Biaya tiap perubahan tampil di sampingnya. Klik **Gabungkan ulang · $…** di kanan atas.

Hanya bagian yang berubah yang dibuat dan ditagih ulang. Suara, still, dan Motion Clip lain dipakai ulang tanpa biaya.
Production yang dibuka ulang melewati semua Review Gate dengan sendirinya, kecuali Recording Gate saat ada Line Suara
saya yang harus direkam ulang. Kalau Quality Check aktif, Scene yang diubah diperiksa lagi.

### 6.4 Working Files dan masa simpannya

Working Files adalah file antara sebuah Production: suara per Line, still, dan Motion Clip. File ini yang membuat
**Buka ulang** murah.

- Working Files dihapus otomatis **14 hari** setelah Final Video dibuat (angka ini bisa diubah di server).
- Final Video dan Publish Kit disimpan selamanya.
- Halaman Final Video menunjukkan sampai kapan Working Files disimpan.

Setelah Working Files dihapus, halaman Final Video menampilkan "Produksi ini tidak bisa dibuka ulang lagi" dan tombol
**Buka ulang** tidak aktif. Untuk mengubah video, klik **Produksi baru dari Idea ini**. Produksi Baru terbuka dengan Idea
yang sama sudah terisi.

---

## 7. Telegram

Dengan Telegram, Anda mendapat notifikasi dan bisa menjawab Idea Gate dan Story Gate dari ponsel. Pengaturannya di
**Pengaturan**, tab **Telegram** (`/pengaturan/telegram`).

### 7.1 Menghubungkan

1. **Buat bot lewat @BotFather**: di Telegram, buka @BotFather, kirim `/newbot`, beri nama, lalu salin token bot.
2. **Tempel token bot**: tempel di baris **Telegram Bot**, lalu klik **Tes & Simpan**.
3. **Kirim /start ke bot dari akun Anda**: halaman menampilkan perintah `/start <kode>`. Kirim perintah itu ke bot Anda,
   atau klik **Buka bot di Telegram dengan kode ini**. Kode berlaku 15 menit.
4. Bot membalas "✅ Terhubung dengan AI Video Studio", dan halaman menampilkan **Terhubung dengan …**.
5. Klik **Kirim pesan tes** untuk memastikan pesan sampai.

Bot hanya merespons chat yang terhubung. Link di pesan Telegram memakai alamat studio yang terakhir Anda pakai saat
membuka tab Telegram. Jadi buka tab ini setidaknya sekali dari alamat studio yang biasa Anda pakai. Kalau token diganti
dengan bot lain, chat terputus dan perlu dihubungkan lagi.

### 7.2 Notifikasi

Di **Kirim notifikasi untuk**, nyalakan atau matikan setiap jenis. Perubahan langsung tersimpan.

| Pilihan | Isi pesan |
|---|---|
| **Review Gate menunggu** | Production menunggu di Idea, Story, Recording, atau Storyboard Gate. Idea dan Story bisa dijawab langsung dari chat. Untuk Recording Gate, pesannya "🎙️ Story siap direkam", dengan jumlah Line yang menunggu rekaman Anda. Jeda keputusan biaya, jeda Quality Check, dan "⏸ Kuota Claude habis" (sekali per waktu reset, berapa pun Production yang dijeda) juga dikirim lewat pilihan ini. |
| **Final Video siap** | Dengan tombol **Unduh MP4** dan **Publish Kit**. |
| **Produksi gagal** | Dengan langkah yang gagal dan tombol **Coba lagi**. Kalau Production berhenti karena saldo provider habis, judulnya "⛔ Kredit habis" dan pesannya menyebut provider dan akunnya (lihat [bagian 13.4](#134-saat-kredit-akun-habis)). |
| **Batas pengeluaran** | Saat 80% dan 100% Monthly Spending Limit. |
| **Autopilot menyetujui** | Ringkasan harian gate yang disetujui Autopilot, dikirim setelah jam 20:00 WIB. |

### 7.3 Menjawab gate dari Telegram

**Idea Gate**: pesan berisi daftar Idea dengan skornya.

| Tombol | Hasilnya |
|---|---|
| **Pilih 1**, **Pilih 2**, … | Memilih Idea itu. Production lanjut ke Story. |
| **Riset ulang** | Bot meminta arahan. Balas dengan arahan Anda, atau kirim `/lewati` untuk riset ulang tanpa arahan. |
| **Tolak semua** | Semua Idea ditolak, Production berhenti. |
| **Buka di web ↗** | Membuka Idea Gate di browser. |

**Story Gate**: pesan berisi judul, hook, jumlah Scene, perkiraan durasi, dan jumlah kata.

| Tombol | Hasilnya |
|---|---|
| **✓ Setujui** | Story disetujui. Production lanjut ke Suara, atau ke Recording Gate kalau ada Line Suara saya. |
| **Minta revisi** | Bot meminta feedback. Balas dengan feedback Anda, atau kirim `/batal` untuk membatalkan. |
| **Tolak** | Story ditolak, Production berhenti. |
| **Buka di web ↗** | Membuka Story Gate di browser. |

**Coded Scenes Gate** (Niche dengan Sumber visual "Coded Scenes"): bot mengirim satu video pratinjau 480p per Scene, dengan
keterangan nomor Scene, durasinya, dan tanda "Title Card" kalau Scene itu jadi Title Card. Setelah itu datang pesan
dengan dua tombol. Pratinjaunya tanpa suara. Pratinjau yang lebih besar dari batas unggah bot Telegram (50 MB) dikirim
sebagai pesan dengan link ke gate di web.

| Tombol | Hasilnya |
|---|---|
| **✓ Setujui semua** | Semua Coded Scene disetujui. Production lanjut ke Render. |
| **Revisi di web ↗** | Membuka Coded Scenes Gate di browser. Revisi per Scene hanya bisa di web, tidak diketik di Telegram. |

Kalau gate ini diatur ke Autopilot dan ada Scene yang jadi Title Card, bot langsung mengirim "⚡ Autopilot menyetujui
Coded Scenes" dengan tombol **Lihat S… di web ↗**, supaya Anda bisa memeriksanya dan menulis ulang bila perlu.

**Recording Gate**, **Storyboard Gate**, keputusan biaya, dan jeda Quality Check hanya bisa dijawab di web. Pesannya
berisi tombol **Buka Recording Gate ↗**, **Buka Storyboard di web ↗**, atau **Putuskan di web ↗**. Link Recording Gate
bisa langsung dibuka di browser ponsel untuk merekam dari sana (lihat [bagian 12.5](#125-merekam-dari-ponsel)).

Kalau gate sudah dijawab di web, tombol di pesan lama tidak berlaku lagi. Bot akan membalas bahwa gate sudah dijawab.

### 7.4 Memutus

Klik **Putuskan** di tab Telegram. Bot berhenti mengirim pesan ke chat itu. Untuk menghubungkan lagi, kirim `/start`
dengan kode baru.

---

## 8. Kalau ada masalah

### 8.1 Production gagal

Production yang gagal berstatus **Gagal**. Di halaman Production muncul kotak merah berjudul, misalnya, "Penggabungan
gagal setelah 2× percobaan otomatis", dengan pesan error dan langkah yang gagal.

1. Baca pesan error-nya. Klik **Lihat log lengkap** untuk melihat Aktivitas.
2. Perbaiki penyebabnya kalau perlu, misalnya key yang ditolak (Pengaturan → API Keys).
3. Klik **Coba lagi dari <langkah>**.

Production melanjutkan dari langkah yang gagal. Suara, still, dan visual yang sudah jadi dipakai ulang, tidak dibuat atau
ditagih dua kali. Anda juga bisa menekan **Coba lagi** di notifikasi Telegram.

Kalau badge-nya **Kredit habis**, saldo akun provider yang habis. Lihat [bagian 8.12](#812-kredit-habis).

### 8.2 Provider sedang bermasalah atau membatasi permintaan

Kalau provider timeout, membatasi jumlah permintaan (rate limit), atau sedang down, studio mencoba lagi sendiri. Default:
paling banyak 5 percobaan, percobaan ulang pertama setelah 10 detik, lalu jedanya berlipat dua sampai paling lama 10
menit. Kalau semua percobaan gagal, Production berstatus Gagal dan bisa dicoba lagi dari langkah itu (lihat 8.1).

Error yang tidak akan berhasil kalau diulang, misalnya key ditolak, langsung membuat langkah itu gagal tanpa percobaan
ulang.

Beberapa kegagalan tidak menghentikan Production:

- **Riset tren**: sumber yang gagal dilewati, riset jalan dengan sumber lain.
- **Background Music** dengan pilihan "Generate AI, library sebagai cadangan": studio memakai track dari folder library.
- **Sound Effect** yang ditolak atau gagal dibuat: dilewati, dicatat di Aktivitas.
- **Character Reference Recurring Character** yang hilang: still dibuat tanpa gambar acuan, dicatat di Aktivitas.

### 8.3 Monthly Spending Limit tercapai

Production asli ditahan (**Dijeda · batas**) dan Schedule dilewati. Pilih salah satu:

- naikkan batas di **Pengeluaran** (`/pengeluaran`), atau
- tunggu bulan berikutnya.

Production yang ditahan berjalan lagi dengan sendirinya. Lihat [bagian 5.4](#54-monthly-spending-limit).

### 8.4 Server atau worker restart

Pekerjaan tidak hilang. Setelah studio hidup lagi, Production melanjutkan dari langkah terakhir yang sudah selesai.
Langkah yang terputus di tengah jalan dilanjutkan paling lama sekitar 10 menit kemudian. Scene, suara, dan file yang
sudah jadi tidak dibuat atau ditagih lagi.

### 8.5 Production lama di status Antre

Paling banyak 2 Production berjalan bersamaan. Yang lain menunggu dengan status **Antre** dan berjalan otomatis saat ada
giliran kosong. Production yang menunggu di Review Gate tidak memakai giliran.

### 8.6 Daftar suara kosong

Daftar suara Narrator dan Character diambil per penyedia, sesuai bahasa Niche. Pastikan:

- key penyedia itu sudah valid di **Pengaturan → API Keys** (untuk Azure: key dan region-nya),
- untuk ElevenLabs: akun Anda punya suara untuk bahasa itu (tambahkan dari Voice Library).

### 8.7 "Belum bisa dibuka ulang"

Working Files Production itu sudah dihapus (lihat [bagian 6.4](#64-working-files-dan-masa-simpannya)). Mulai Production
baru dari Idea yang sama.

### 8.8 Lupa password

Password di-reset dari server dengan perintah `reset-password`. Lihat [bagian 9.3](#93-lupa-password).

Kalau login terkunci karena terlalu banyak password salah, tunggu 15 menit lalu coba lagi.

### 8.9 Azure Speech menolak karena kuota

Tier gratis Azure (F0) memberi 500.000 karakter per bulan dan 20 permintaan per menit. Batas per menit dijaga studio
sendiri: suara Azure dibuat satu per satu, jadi langkah Suara bisa lebih lambat daripada dengan ElevenLabs. Kalau kuota
bulanan habis, langkah Suara gagal dengan pesan "Azure Speech refused the Line (403): Azure Speech's free quota … is used
up or was exceeded". Studio tidak pindah ke ElevenLabs sendiri.

- Tunggu kuota bulan berikutnya, lalu klik **Coba lagi dari Suara**. Line yang sudah disuarakan tidak dibuat ulang.
- Untuk Production berikutnya, pilih suara ElevenLabs di Niche (atau di **Suara Narator** saat Produksi Baru) kalau
  tidak mau menunggu.

Kalau pesannya "Azure Speech refused the key (401)", key atau region-nya salah: simpan ulang di **Pengaturan → API
Keys**.

### 8.10 Masalah Claude

| Gejala | Artinya dan solusinya |
|---|---|
| **Dijeda · kuota Claude, lanjut pukul HH:MM** | Kuota langganan habis. Tidak perlu apa-apa; Production lanjut sendiri. Lihat [bagian 10.3](#103-saat-kuota-langganan-habis). |
| Gagal dengan "Claude rejected the subscription token" | Token aktif salah, dicabut, atau kedaluwarsa (berlaku 1 tahun). Buat token baru dengan `claude setup-token`, simpan di **Pengaturan → Claude** (**Ganti token**, atau **Tambah token** lalu **Aktifkan**), lalu **Coba lagi**. |
| Gagal dengan "no Claude subscription token is saved" | Backend **Langganan** dipilih, tetapi token belum disimpan. Tambahkan di **Pengaturan → Claude**, atau pilih **API key**. |
| **Kredit habis** dengan backend **API key** | Saldo akun Anthropic habis ("credit balance is too low"). Isi saldo di console.anthropic.com atau aktifkan akun Anthropic lain, lalu **Coba lagi** (lihat [bagian 13.4](#134-saat-kredit-akun-habis)). |
| Gagal dengan "the Claude Code CLI is not installed" | CLI `claude` tidak ditemukan di server. Image Docker sudah memuatnya, jadi ini biasanya hanya terjadi saat studio dijalankan tanpa Docker: atur `CLAUDE_BIN` (lihat [Panduan Setup](setup.md#4-pengaturan-opsional)), atau pilih **API key**. |
| Gagal dengan "Claude declined to write this" | Claude menolak menulis isi ini. Ubah Idea atau arahannya, lalu coba lagi. |

### 8.11 Masalah merekam suara

Pesan saat merekam atau meng-upload take, dan artinya, ada di [bagian 12.9](#129-kalau-ada-masalah).

### 8.12 Kredit habis

Production berhenti dengan badge **Kredit habis**, dan kotaknya berjudul misalnya "fal.ai: saldo akun “Pribadi” habis".
Provider menolak permintaan karena saldo atau kredit akun aktifnya habis. Studio tidak mencoba ulang sendiri dan tidak
pindah akun atau provider sendiri.

Isi saldo akun itu, atau aktifkan akun lain di **Pengaturan → API Keys**, lalu klik **Coba lagi dari <langkah>**.
Langkah lengkapnya ada di [bagian 13.4](#134-saat-kredit-akun-habis).

---

## 9. Akun

Studio hanya punya satu akun, milik Operator, dengan satu password. Tidak ada nama pengguna, akun lain, atau reset lewat
email.

### 9.1 Mengganti password (`/pengaturan/password`)

1. Buka **Pengaturan**, tab **Password**.
2. Isi **Password lama**: password yang dipakai sekarang.
3. Isi **Password baru** (minimal 12 karakter, sama seperti saat setup).
4. Isi **Konfirmasi password baru** dengan password baru yang sama.
5. Klik **Ganti password**.

Kalau berhasil, muncul pesan "Password diganti." Semua sesi di perangkat lain otomatis keluar, dan pesan menyebut berapa
sesi yang dikeluarkan, misalnya "Password diganti. 2 sesi lain sudah dikeluarkan." Browser yang Anda pakai untuk mengganti
password tetap masuk. Ganti password segera kalau perangkat yang pernah masuk ke studio hilang atau dipinjam orang lain.

| Pesan | Artinya |
|---|---|
| **Minimal 12 karakter.** | Password baru terlalu pendek. |
| **Password tidak sama.** | Konfirmasi berbeda dari password baru. Pesan ini muncul langsung saat Anda mengetik. |
| **Password lama salah. Sisa N percobaan sebelum dikunci 15 menit.** | Password lama yang Anda isi salah. |
| **Terlalu banyak password salah. Coba lagi dalam N menit.** | Password lama salah 5 kali berturut-turut. |

Password lama yang salah dihitung bersama password salah di halaman Masuk: 5 kali salah berturut-turut, dari halaman mana
pun, mengunci login dan penggantian password selama 15 menit. Kesalahan di kolom password baru atau konfirmasi tidak
dihitung.

### 9.2 Keluar

Klik **Keluar** di bagian bawah menu kiri. Sesi di browser itu berakhir dan halaman **Masuk** terbuka. Sesi di perangkat
lain tidak terpengaruh; untuk mengeluarkan semuanya, ganti password (bagian 9.1).

Selalu klik Keluar setelah memakai studio di komputer bersama. Tanpa Keluar, browser itu tetap masuk selama 30 hari.

### 9.3 Lupa password

Karena tidak ada email, password yang terlupa di-reset dari server dengan perintah `reset-password`. Anda (atau orang
yang mengurus server) butuh akses ke server lewat SSH.

1. Di server, jalankan:

   ```sh
   cd /opt/ai-video-generator
   docker compose exec app ai-video-generator reset-password
   ```

2. Perintah bertanya dulu. Ketik `ya` lalu Enter. Jawaban lain membatalkan reset, dan password tidak diubah.
3. Perintah menulis, misalnya, "Password Operator dihapus dan 1 sesi diakhiri."
4. Segera buka `https://<alamat-studio>/setup` dan buat password baru (lihat [bagian 2.1](#21-membuat-password-operator)).
   Sampai password baru dibuat, siapa pun yang membuka alamat studio bisa membuatnya.

Reset ini menghapus password, kunci login, dan semua sesi. API key, token Claude, Niche, Production, dan video tidak
tersentuh. Di langkah API key setup, key yang sudah tersimpan langsung tampil **Valid**, jadi Anda cukup klik
**Selesai**. Detail teknisnya (misalnya `--yes` untuk skrip) ada di
[Panduan Setup](setup.md#7-lupa-password-operator).

---

## 10. Claude lewat langganan

Claude meriset tren, menilai Idea, menulis dan mengecek Story, membuat Publish Kit, dan menjalankan Quality Check
(Penulisan dan Quality Check bisa dipindah ke model Anda sendiri, lihat [bagian 16](#16-llm-custom-model-bahasa-anda-sendiri)).
Studio bisa memanggil Claude dengan dua cara, yang dipilih di **Pengaturan**, tab **Claude & LLM** (`/pengaturan/claude`),
bagian **Backend Claude**:

| Backend | Cara kerja | Biaya |
|---|---|---|
| **Langganan (Claude CLI)** | Studio menjalankan Claude Code CLI di server, masuk dengan langganan Claude Pro/Max Anda lewat token dari `claude setup-token`. | Sudah termasuk langganan. Dihitung $0 di studio. |
| **API key** | Studio memanggil API Anthropic dengan API key dari tab **API Keys**. | Ditagih Anthropic per token, sesuai tarif API. |

Satu pilihan ini berlaku untuk semua pekerjaan Claude di semua Niche. Instalasi baru memakai **Langganan**. Studio yang
sudah punya API key Anthropic sebelum fitur ini ada tetap memakai **API key** sampai Anda menggantinya.

Anthropic mengizinkan pemilik langganan memakai Claude Code yang asli dengan langganannya sendiri, tetapi batas pemakaian
langganan dirancang untuk pemakaian pribadi yang wajar. Studio yang berjalan otomatis tidak jelas termasuk di situ, dan
studio menyimpan token Anda (terenkripsi). Anthropic bisa mencabut token atau membatasi akun tanpa pemberitahuan. Risiko
ini Anda terima secara sadar (lihat [ADR-0007](adr/0007-claude-through-the-subscription-cli.md)). Kalau itu terjadi, pindah
ke API key (bagian 10.4).

### 10.1 Menghubungkan langganan

Langkah ini dilakukan sekali di laptop Anda, bukan di server. Server tidak perlu login apa pun.

1. Di laptop yang punya browser, pasang Claude Code (<https://code.claude.com/docs>).
2. Di terminal laptop, jalankan:

   ```sh
   claude setup-token
   ```

3. Browser terbuka. Login dengan akun Claude Pro/Max Anda.
4. Terminal menampilkan token yang diawali `sk-ant-oat01-`. Token ini berlaku **1 tahun**. Salin token itu.
5. Di studio, buka **Pengaturan → Claude** dan pastikan **Langganan (Claude CLI)** terpilih. Di bagian **Token
   langganan**, klik **Tambah token** (kalau belum ada token, formnya langsung terbuka).
6. Di form **Token baru · akun Claude**, isi **Nama akun** (hanya untuk Anda, misalnya Pribadi atau Kantor), tempel token
   di **Token langganan**, lalu klik **Tes & simpan**.

Studio mengetes token dengan satu panggilan kecil ke Claude sebelum menyimpannya:

- Kalau berhasil, muncul "Token <nama> valid dan tersimpan (terenkripsi)." Setelah itu hanya 4 karakter terakhir token
  yang tampil, dan token tidak bisa dibaca lagi dari layar.
- Kalau Claude menolak, muncul "Claude menolak token ini (…). Tidak ada yang disimpan." Jalankan lagi `claude
  setup-token` dan tempel token barunya.
- Kalau token belum bisa dites (misalnya Claude sedang tidak bisa dihubungi), token juga belum disimpan. Coba lagi nanti.

Setiap token adalah satu Provider Account Claude. Anda bisa menyimpan beberapa token, satu per akun Claude, dan tepat satu
yang **Aktif**. Token aktif dipakai semua langkah Claude; sisanya disimpan untuk dipakai nanti. Token pertama langsung
aktif. Token yang sudah tersimpan sebelum fitur akun ada menjadi akun **Utama**.

Setiap baris token menampilkan namanya, "Ditambahkan <tanggal> · berlaku s.d. <tanggal>" (tanggal ditambahkan plus satu
tahun), dan badge:

| Badge | Artinya |
|---|---|
| **Aktif** | Token ini yang dipakai sekarang. |
| **Valid** | Token tersimpan dan berhasil dites. |
| **Batas tercapai · reset <jam> WIB** | Token berlaku, tetapi batas pemakaian akun Claude itu sedang habis (bagian 10.3). |
| **Tidak terbaca** | Token tersimpan tetapi tidak bisa dibuka lagi oleh studio. Simpan ulang dengan **Ganti token**. |

Tombol di setiap baris:

- **Aktifkan**: menjadikan token itu aktif. Muncul "Akun <nama> aktif. Langkah Claude berikutnya memakai token ini;
  produksi yang menunggu kuota langsung lanjut."
- **Ganti token**: mengganti nama akun, dan kalau diisi, tokennya. Token baru dites dulu sebelum disimpan. Kosongkan kolom
  token kalau hanya mengganti nama.
- Ikon tempat sampah: menghapus token, setelah Anda konfirmasi. Token aktif tidak bisa dihapus selama masih ada token
  lain: aktifkan token lain dulu.

Buat token baru sebelum setahun lewat. Token yang kedaluwarsa atau dicabut membuat Production gagal dengan pesan "Claude
rejected the subscription token": buat token baru, simpan dengan **Ganti token** (atau tambahkan dan aktifkan), lalu
klik **Coba lagi** di Production itu.

### 10.2 Biaya lewat langganan

Panggilan lewat langganan dihitung **$0** terhadap Video Budget dan Monthly Spending Limit, karena tidak ada tagihan
tambahan. CLI tetap melaporkan berapa kira-kira harganya kalau lewat API. Perkiraan itu hanya info: totalnya untuk bulan
ini tampil di tab Claude ("Estimasi bulan ini (dari CLI, hanya info)"), dan di halaman **Pengeluaran** baris providernya
bernama **Claude langganan · $0, estimasi di Pengaturan**.

Yang membatasi pemakaian lewat langganan adalah kuota paket Claude Anda, bukan Monthly Spending Limit.

### 10.3 Saat kuota langganan habis

Paket Claude punya batas pemakaian per jendela waktu. Kalau batas itu tercapai di tengah Production:

- Langkah yang sedang memakai Claude dijeda, bukan gagal. Production berstatus **Dijeda · kuota Claude, lanjut pukul
  HH:MM**, dengan jam dalam WIB. Aktivitas mencatat langkah mana yang dijeda.
- Production lanjut sendiri sekitar 1 menit setelah kuota di-reset. Kalau jam reset tidak bisa dibaca dari pesan Claude,
  studio mencoba lagi setelah 1 jam.
- Telegram mengirim "⏸ Kuota Claude habis" sekali per waktu reset, berapa pun Production yang dijeda (lewat pilihan
  **Review Gate menunggu**).
- Tab Claude menampilkan "Batas pemakaian akun “<nama>” tercapai · reset <jam>".
- Studio **tidak pernah** pindah ke API key sendiri, jadi tidak ada tagihan tak terduga.

Production yang dijeda karena kuota tetap memakai satu dari 2 giliran berjalan. Production lain bisa menunggu dengan
status **Antre** sampai jeda selesai.

Tidak ada yang perlu Anda lakukan. Kalau tidak mau menunggu:

- **Aktifkan token akun Claude lain** di **Pengaturan → Claude**. Production yang menunggu kuota langsung lanjut dengan
  akun itu, selama batas akun itu sendiri tidak sedang habis. Mengganti token akun aktif dengan token yang berlaku juga
  melanjutkannya.
- Atau pindah ke API key (bagian 10.4) untuk Production berikutnya. Production yang sudah dijeda tetap menunggu sampai
  jam yang tertulis, lalu lanjut dengan backend yang terpilih saat itu.

Studio tidak pernah pindah ke token lain sendiri.

### 10.4 Pindah ke API key

1. Buat API key di console.anthropic.com (menu API Keys).
2. Buka **Pengaturan → API Keys**, isi baris **Anthropic (Claude)**, lalu klik **Tes & Simpan**.
3. Buka **Pengaturan → Claude** dan klik **API key** di **Backend Claude**. Muncul pesan "Claude kini memakai API key
   Anthropic."

Pilihan berlaku untuk panggilan Claude berikutnya. Sejak itu Claude ditagih per token dan dihitung terhadap Video Budget
dan Monthly Spending Limit, seperti provider lain. Token langganan tetap tersimpan: untuk kembali, klik **Langganan
(Claude CLI)** di tab yang sama.

Riset tren dengan pencarian web dan Quality Check dengan gambar lewat langganan belum diuji dengan token sungguhan. Kalau
langkah itu terus gagal dengan backend Langganan sementara token **Valid**, pakai API key sambil menunggu perbaikan.

---

## 11. Mode hemat

Claude hanya membuat teks, bukan gambar atau video. Gambar dan video dibuat oleh fal.ai atau Google Gemini, dan yang
bisa dilakukan adalah memilih model termurahnya. "Mode hemat" bukan tombol, melainkan kombinasi pengaturan di bawah ini. Semuanya diatur per
Niche, kecuali backend Claude yang berlaku untuk semua Niche. Anda bisa membuat satu Niche hemat dan Niche lain tetap
dengan kualitas penuh.

| Pengaturan | Di mana | Yang dihemat | Yang dikorbankan |
|---|---|---|---|
| Semua Scene Animated Still | Niche → **Gaya & Suara** → **Model video**, atau Video Budget rendah | Motion Clip, biaya terbesar | Tidak ada gerakan dari model video, hanya gerak kamera |
| Model gambar dan video murah: **FLUX.2 Dev** + **Seedance 1.0 Pro Fast** di fal.ai, atau **Nano Banana 2 · hemat** + **Omni Flash 360p** di Google | Niche → **Gaya & Suara** → **Model gambar** dan **Model video (Motion Clip)** | Still Storyboard, still Character, dan Motion Clip | Sedikit kualitas; dengan Google, resolusi |
| **Hanya library lokal** | Niche → **Musik & SFX** | Musik ElevenLabs | Musik tidak dibuat khusus untuk Story |
| Sound Effect mati | Niche → **Musik & SFX** | Sound Effect ElevenLabs | Tidak ada Sound Effect |
| Suara Azure | Niche → **Gaya & Suara** → **Suara Narator** | Suara ElevenLabs | Pilihan suara sedikit, kuota bulanan |
| Claude lewat langganan | **Pengaturan → Claude** | Semua biaya Claude | Bisa dijeda berjam-jam saat kuota habis |

Untuk mencoba pengaturan baru tanpa biaya sama sekali, jalankan dulu sebagai Dry Run (lihat
[bagian 4.1](#41-produksi-baru)).

### 11.1 Semua Scene menjadi Animated Still

Ada dua cara:

- **Paling pasti**: di tab **Gaya & Suara**, pilih **Model video** = **Tanpa Motion Clip · Animated Still saja**. Semua
  Scene langsung menjadi Animated Still dan Video Budget tidak perlu diatur. Di Storyboard Gate, pilihan **Jadikan Motion
  Clip** tidak tersedia.
- **Lewat Video Budget**: biarkan model video terpilih, tetapi isi **Video Budget (USD)** yang rendah, misalnya $0.50.
  Studio men-Downgrade Motion Clip menjadi Animated Still sampai biayanya muat (lihat [bagian 5.2](#52-downgrade)). Cara
  ini memberi Motion Clip kalau budget-nya ternyata cukup, tetapi hasilnya kurang bisa ditebak.

Hati-hati dengan Video Budget yang terlalu rendah. Perkiraan biaya di Storyboard Gate juga menghitung yang sudah terpakai
(suara, still, Character Reference) dan Background Music yang masih akan dibuat. Kalau budget lebih kecil dari itu, meski
semua Scene sudah Animated Still, Production dijeda untuk keputusan biaya, juga di Autopilot (lihat
[bagian 5.3](#53-jeda-keputusan-biaya)). Dengan **Tanpa Motion Clip**, jeda ini tidak terjadi.

Yang dikorbankan: Animated Still adalah satu gambar dengan gerak kamera. Tidak ada orang yang bergerak, api yang menyala,
atau air yang mengalir. Untuk Niche cerita atau fakta dengan narasi kuat, ini biasanya cukup.

### 11.2 Model gambar dan video murah

Ada dua setelan murah. Keduanya dipilih di tab **Gaya & Suara** (lihat
[bagian 3.2](#32-tab-gaya--suara-nichenomorgaya-suara)).

**Runware** (default untuk Niche baru): Seedream 5.5 dan Seedance 1.0 Pro Fast, sekitar $0.25 per video untuk still
saja dan $0.56 dengan 3 Motion Clip. Lihat [bagian 15](#15-runware).

**fal.ai murah** (default sebelum Runware):

- **Model gambar** = **FLUX.2 Dev**: sekitar 2,4 sen per still 1080×1920.
- Still yang menampilkan Character dibuat oleh **Seedream 4.5 Edit**, otomatis untuk semua model gambar fal.ai: 4 sen per
  still, dengan paling banyak 10 Character Reference.
- **Model video** = **Seedance 1.0 Pro Fast**: sekitar 11 sen per klip 5 detik (720p).

**Google, dibayar kredit Google AI Pro**:

- **Model gambar** = **Nano Banana 2 · hemat** (0.5K): 4,5 sen per still, termasuk still dengan Character.
- **Model video** = **Omni Flash 360p**: 2,3 sen per detik, sekitar 12 sen per klip 5 detik.
- Selama kredit $10 per bulan masih ada, Google yang membayarnya, bukan Anda. Setelah kredit habis, setelan ini lebih
  mahal daripada fal.ai murah. Cara menyiapkannya ada di [bagian 14](#14-google-gemini).

**Biaya per video** dengan harga daftar, untuk 10 still (3 dengan Character), dan untuk 10 still ditambah 3 Motion Clip
5 detik. Harga dibaca dari halaman harga resmi fal.ai dan Google pada **2026-12-06**
([image-video-providers.md](research/image-video-providers.md), [gemini-media.md](research/gemini-media.md)). Harga
provider sering berubah; perkiraan terbaru selalu tampil di daftar model Niche.

| Setelan | Still saja | Dengan 3 Motion Clip |
|---|---|---|
| fal.ai sebelum pembaruan ini (FLUX 1.1 Pro + FLUX Kontext untuk Character + Kling 2.1 Standard) | $0.80 | $1.64 |
| fal.ai murah (FLUX.2 Dev + Seedream 4.5 Edit + Seedance 1.0 Pro Fast) | $0.29 | $0.61 |
| Google 1K + Omni Flash 360p | $0.67 | $1.02 |
| Google 0.5K + Omni Flash 360p | $0.45 | $0.80 |

Biaya Google dicatat dengan harga daftar ini di Video Budget dan Monthly Spending Limit, meski kredit $10 yang
membayarnya (lihat [bagian 5.5](#55-halaman-pengeluaran-pengeluaran)).

Masih ada yang lebih murah untuk still biasa: **FLUX.1 Schnell** (paling murah, kualitas terendah), kurang dari 1 sen
per still. Still dengan Character tetap dibuat oleh Seedream 4.5 Edit.

Yang dikorbankan:

- Model murah lebih sering menghasilkan cacat seperti tangan rusak atau teks kacau, terutama FLUX.1 Schnell. Akibatnya
  Quality Check lebih sering gagal, dan still harus dibuat ulang (lihat [bagian 4.7](#47-jeda-quality-check)).
- **Nano Banana 2 · hemat** dibuat di 0.5K (384×688 untuk 9:16) lalu di-upscale ke 1080×1920, dan **Omni Flash 360p**
  juga beresolusi rendah. Hasilnya kurang tajam di Final Video 1080p. Nano Banana 2 (1K) lebih tajam, $0.67 per video.
- Character Reference baru juga ada biayanya. Niche yang paling hemat hanya memakai Narrator, tanpa Character yang
  berbicara.

### 11.3 Background Music dari library lokal

Di tab **Musik & SFX**, pilih **Sumber Background Music** = **Hanya library lokal**. Musik selalu diambil dari folder
library, tanpa biaya. Folder harus sudah diatur di tab **Gaya & Suara** (lihat [bagian 3.2](#32-tab-gaya--suara-nichenomorgaya-suara)),
dengan satu sub-folder per mood. Cara menaruh file di server ada di [Panduan Setup](setup.md#library-musik).

Sumber musik yang aman untuk video yang di-upload:

- **Pixabay Music** (pixabay.com/music): gratis, boleh untuk video komersial dan yang dimonetisasi, tanpa wajib
  mencantumkan nama pembuat (Pixabay Content License). Yang dilarang antara lain menjual atau membagikan ulang file
  musiknya sendiri, terpisah dari video Anda.
- **Musik CC0** (public domain), misalnya dari FreePD (freepd.com) atau karya lain yang jelas berlabel CC0: boleh dipakai
  untuk apa saja tanpa izin dan tanpa atribusi.

Hindari musik berlisensi CC BY-NC (tidak boleh komersial) atau CC BY-ND, dan musik yang lisensinya tidak jelas. CC BY
boleh, tetapi wajib mencantumkan nama pembuat di deskripsi video: tambahkan sendiri ke Publish Kit, karena studio tidak
melakukannya.

Simpan catatan sumber dan lisensi setiap track, misalnya file teks di folder yang sama berisi link halaman track dan
tanggal unduh. Untuk Pixabay, unduh saat login, supaya track tercatat di riwayat unduhan akun Anda, dan simpan bukti
lisensinya.

**Content ID YouTube.** Sebagian pembuat musik mendaftarkan karyanya, termasuk yang ada di Pixabay, ke sistem Content
ID. Video Anda bisa mendapat klaim hak cipta meski lisensinya sah. Biasanya video tetap tayang, tetapi iklan atau
pendapatannya dialihkan ke pengklaim, dan kadang video diblokir di sebagian negara. Kalau itu terjadi, ajukan sanggahan
(dispute) di YouTube Studio dengan link halaman track dan bukti lisensi. Untuk mengurangi risiko, pilih track yang di
halamannya tidak menyebut Content ID. CC0 pun tidak menjamin bebas klaim, karena orang lain bisa saja mendaftarkan musik
yang sama secara keliru.

Yang dikorbankan: musik tidak dibuat sesuai Story. Studio hanya memilih track dari mood yang paling cocok, dan track yang
sama bisa muncul berulang di banyak video kalau library-nya kecil.

### 11.4 Sound Effect dimatikan

Di tab **Musik & SFX**, matikan **Aktifkan Sound Effect**. Penulis tidak lagi menandai momen Sound Effect, dan tidak ada
biaya ElevenLabs untuk efek. Sound Effect hanya bisa dibuat oleh ElevenLabs; tidak ada library Sound Effect lokal.

Yang dikorbankan: tidak ada suara pintu berderit, langkah kaki, dan sejenisnya. Video hanya berisi suara Line dan
Background Music.

### 11.5 Suara Azure

Simpan key Azure Speech di **Pengaturan → API Keys** (lihat [bagian 2.2](#22-memasukkan-api-key-provider)), lalu pilih
suara dari kelompok **Azure Speech · Gratis F0** sebagai **Suara Narator** Niche. Character baru otomatis ikut memakai
suara Azure. Suara Azure dihitung $0.
Alternatif lain yang hampir gratis adalah merekam suara sendiri (lihat [bagian 12](#12-merekam-suara-sendiri)).

Tier gratis F0 memberi **500.000 karakter per bulan**, kira-kira 400–500 voiceover satu menit. Setiap kali suara dibuat
ulang, kuotanya ikut terpakai: penyesuaian durasi otomatis (sampai 2 kali) dan **Edit satu Line** saat Buka ulang.

Yang dikorbankan:

- Pilihan suara sedikit. Untuk Bahasa Indonesia hanya ada **Gadis** dan **Ardi**, jadi dalam Story dengan banyak
  Character, beberapa Character memakai suara yang sama.
- Suara dibuat satu per satu (paling banyak 20 permintaan per menit), jadi langkah Suara lebih lambat.
- Kalau kuota bulanan habis, langkah Suara gagal dan studio tidak pindah ke ElevenLabs sendiri (lihat
  [bagian 8.9](#89-azure-speech-menolak-karena-kuota)).

Anda bisa mencampur: misalnya Narrator Azure dan Recurring Character dengan suara ElevenLabs.

### 11.6 Claude lewat langganan

Pilih **Langganan (Claude CLI)** di **Pengaturan → Claude** (lihat [bagian 10](#10-claude-lewat-langganan)). Riset,
Story, revisi, Publish Kit, dan Quality Check menjadi $0. Karena Quality Check tidak lagi menambah biaya, biarkan tetap
aktif. Dengan backend API key, mematikan Quality Check menghemat biaya Claude, dengan risiko cacat visual lolos.

Yang dikorbankan: saat kuota paket habis, Production dijeda sampai kuota di-reset, kadang berjam-jam (lihat
[bagian 10.3](#103-saat-kuota-langganan-habis)). Ada juga risiko kebijakan Anthropic yang dijelaskan di bagian 10.

### 11.7 Yang tetap berbayar

Dengan semua pengaturan di atas, biaya yang tersisa hampir hanya dari model gambar (fal.ai atau Google): satu still per
Scene, still yang dibuat ulang, dan Character Reference. Production yang hanya memakai Narrator biasanya habis beberapa sen saja. Lihat
rinciannya di **Total biaya** di halaman Final Video dan di halaman **Pengeluaran**.

---

## 12. Merekam suara sendiri

Selain suara ElevenLabs dan Azure, Narrator atau satu Recurring Character bisa memakai suara Anda sendiri. Line yang
diucapkan dengan **Suara saya** disebut **Recorded Line**. Setelah Story disetujui, Production berhenti di **Recording
Gate** sampai Anda merekam setiap Recorded Line. Line lain tetap disuarakan TTS seperti biasa.

Rekaman Anda (**take**) diperlakukan sama seperti suara TTS: Scene mengikuti panjangnya, Background Music dikecilkan
saat Anda bicara, dan Captions mengikuti setiap kata.

### 12.1 Memilih "Suara saya"

Di setiap daftar suara ada kelompok **Suara saya · Rekaman** dengan satu pilihan, **Suara saya (rekaman)**. Pilih di:

| Tempat | Siapa yang memakai suara Anda |
|---|---|
| Niche → **Gaya & Suara** → **Suara Narator** | Narrator di setiap Production Niche itu. |
| **Produksi Baru** → **Ubah** Format → **Suara Narator** | Narrator di Production ini saja. |
| Niche → **Characters** → **Suara** | Satu Recurring Character. Karena setiap Recurring Character harus punya suara berbeda, hanya satu yang bisa memakai Suara saya. |

Character baru yang ditulis Claude untuk sebuah Story tidak pernah mendapat Suara saya. Jadi Anda bisa, misalnya,
menjadi Narrator sementara para Character disuarakan ElevenLabs atau Azure.

Suara saya tidak punya contoh suara untuk diputar. Tidak ada biaya TTS untuk Recorded Line; yang ditagih hanya
penyelarasan kata, sekitar $0.20 per jam audio (lihat [bagian 12.7](#127-arti-timing-perkiraan)).

Karena Recording Gate selalu menunggu Anda, Production dengan Suara saya tidak bisa berjalan sendiri dari awal sampai
akhir, juga kalau semua Review Gate di Autopilot atau Production dimulai oleh Schedule.

### 12.2 Recording Gate (`/produksi/<nomor>/rekaman`)

Setelah Story disetujui, langkah **Rekaman** di pipeline berjalan. Kalau Story tidak punya Recorded Line, langkah ini
langsung lewat. Kalau punya, Production berstatus **Recording Gate** dan menunggu. Anda diberi tahu lewat:

- tombol **Buka Recording Gate** di halaman Production;
- pesan Telegram "🎙️ Story siap direkam", dengan tombol **Buka Recording Gate ↗** (kalau notifikasi **Review Gate
  menunggu** aktif).

Production yang menunggu di sini tidak memakai giliran (paling banyak 2 Production berjalan bersamaan).

Story di Recording Gate sudah final dan tidak bisa diedit lagi. Kalau ada Line yang ingin diubah, ubah sebelum
menyetujui Story di Story Gate.

**Isi halaman**

- **Kepala Story**: judul, rasio, perkiraan durasi dari target (misalnya "≈ 0:52 dari 1:00"), jumlah Scene, dan
  Narrator.
- **Line untuk direkam**: semua Line Story secara berurutan, dengan nomor, pembicara, dan teksnya. Kolom kanan
  menunjukkan statusnya:

  | Tanda | Artinya |
  |---|---|
  | **Berikutnya** | Recorded Line pertama yang belum punya take. |
  | **Belum** | Recorded Line yang belum punya take. |
  | Pemutar audio | Take yang sudah tersimpan. Klik putar untuk mendengarnya. Bisa diberi tanda **Timing perkiraan**. |
  | "TTS setelah Lanjut" | Line ini disuarakan TTS (badge berisi nama suaranya) setelah Anda klik Lanjut. Tidak perlu direkam. |

  Klik teks sebuah Recorded Line untuk membukanya di teleprompter, misalnya untuk merekam ulang.
- **Total durasi**: "X dtk / target Y dtk", dengan badge **Dalam ±10%** atau **Di luar ±10%**. Take dihitung sesuai
  panjang aslinya. Line TTS yang belum disuarakan diperkirakan dari jumlah katanya. Ada jeda 150 ms di antara Line.
- **Rekam suara Anda**: badge **Menunggu rekaman Anda** atau **Semua Line terekam**, dan meter **Terekam** (misalnya
  "2 / 5 Line").

**Tindakan**

| Tindakan | Hasilnya |
|---|---|
| **Mulai merekam · Line N** (atau **Lanjut merekam · Line N**) | Membuka teleprompter di Recorded Line pertama yang belum punya take. |
| **Lanjut ke Suara** | Aktif setelah semua Recorded Line punya take. Recording Gate selesai, Line lain disuarakan TTS, lalu Production lanjut ke Storyboard. |

**Durasi tidak disesuaikan otomatis.** Production tanpa Suara saya memendekkan atau memanjangkan Story sendiri kalau
durasinya meleset lebih dari ±10%. Dengan Recorded Line, hal ini tidak dilakukan, karena menulis ulang Story akan
membuang take Anda. Kalau totalnya **Di luar ±10%**, rekam ulang beberapa Line dengan tempo lebih cepat atau lebih
lambat, atau lanjut saja. Final Video kemudian sedikit lebih panjang atau lebih pendek dari target.

### 12.3 Teleprompter (`/produksi/<nomor>/rekaman/<line>`)

Teleprompter menampilkan satu Recorded Line per layar:

- di atas: "Line N dari M · Suara saya" dengan garis kemajuan, dan link ke Recorded Line sebelum dan sesudahnya (di
  ujung daftar, link **Daftar Line** kembali ke Recording Gate);
- Scene tempat Line itu berada beserta deskripsi visualnya;
- Line sebelum dan sesudahnya dengan huruf redup, agar Anda tahu konteksnya;
- nama pembicara dan teks Line dengan huruf besar;
- **Catatan pembawaan** dari Claude, misalnya "pelan, berbisik, jeda sebelum kata terakhir" (bisa diubah di Story Gate,
  lihat [bagian 4.5](#45-story-gate-produksinomorstory)).

Di samping (di ponsel: di bawah) ada perekam dengan status (**Siap merekam**, **Meminta izin mikrofon…**, **REC ·
merekam**, **Menyimpan take…**), pengukur waktu, **Target ± X dtk** (perkiraan panjang Line ini), dan bar **Durasi**
yang terisi saat Anda merekam.

**Merekam satu Line**

1. Klik tombol bulat besar, atau tekan **Spasi**.
2. Pertama kali, browser meminta izin memakai mikrofon. Pilih **Izinkan** (Allow).
3. Saat badge **REC · merekam** muncul, baca Line-nya.
4. Klik tombol itu lagi, atau tekan **Spasi**, untuk berhenti.
5. Take langsung di-upload dan disimpan. Muncul pesan "Take 1 tersimpan · 4.6 dtk".
6. Dengarkan di kotak **Take sebelumnya**. Kalau kurang pas, klik **Rekam ulang**. Take terbaru selalu menggantikan yang
   lama; badge "Take N · X dtk" menunjukkan sudah berapa kali Line ini direkam.
7. Klik **Pakai take ini · Line berikutnya** untuk pindah ke Recorded Line berikutnya. Di Line terakhir tombolnya
   **Pakai take ini · kembali ke daftar**. Tombol ini aktif setelah Line punya take.

Yang perlu diketahui:

- Pindah ke Line lain saat sedang merekam membatalkan rekaman itu. Rekaman yang dibatalkan tidak disimpan.
- **Spasi** tidak bekerja saat kursor ada di tombol atau kolom isian. Klik bagian kosong halaman dulu.
- Setiap take dirapikan otomatis: dijadikan mono, hening di awal dan akhir dipotong (disisakan 0,1 detik), dan
  volumenya disamakan dengan suara TTS. Anda tidak perlu mengeditnya sendiri. Hening dan suara di tengah Line tidak
  diubah.
- Setelah Recording Gate dilewati, teleprompter menampilkan "Recording Gate sudah dilewati" dan take tidak bisa diganti
  lagi di sini (lihat [bagian 12.8](#128-mengubah-line-yang-sudah-direkam)).

### 12.4 Tips mikrofon

- **Ruangan tenang.** Matikan kipas, AC, dan TV. Ruangan dengan kasur, gorden, atau lemari baju bergema lebih sedikit
  dibanding kamar mandi atau ruangan kosong. Studio hanya memotong hening yang benar-benar sunyi; dengung ruangan yang
  cukup keras tidak terpotong dan ikut dikeraskan saat volume disamakan.
- **Mikrofon yang lebih baik.** Headset, mikrofon USB, atau mikrofon ponsel biasanya lebih jernih daripada mikrofon
  bawaan laptop. Kalau ada beberapa mikrofon, pilih yang benar di pengaturan situs browser atau di pengaturan suara
  sistem.
- **Jarak tetap.** Bicara sekitar sejengkal (15–20 cm) dari mikrofon, sedikit dari samping agar bunyi "p" dan "b" tidak
  meletup. Pakai jarak, posisi, dan ruangan yang sama untuk semua Line, supaya suaranya terdengar menyatu. Penyamaan
  volume tidak mengubah warna suara.
- **Jangan terlalu keras.** Suara yang pecah (clipping) tidak bisa diperbaiki. Rekam satu Line percobaan dan dengarkan
  dengan headphone sebelum merekam semuanya.
- **Beri jeda.** Tunggu sampai badge **REC · merekam** muncul, ambil napas, baru bicara. Jeda di awal dan akhir dipotong
  otomatis.
- **Baca persis seperti naskah.** Studio mencocokkan rekaman dengan teks Line untuk menentukan waktu setiap kata. Kata
  yang dilewati, ditambah, atau diganti membuat take diberi tanda **Timing perkiraan**. Captions selalu menampilkan teks
  naskah, bukan apa yang Anda ucapkan.
- **Ikuti Catatan pembawaan dan Target.** Target adalah perkiraan panjang Line pada kecepatan narasi biasa. Bar
  **Durasi** membantu Anda menjaga tempo.
- **Rekam sekali duduk.** Suara bisa berubah di hari lain atau setelah lama bicara. Siapkan air minum.

### 12.5 Merekam dari ponsel

Mikrofon ponsel sering lebih bagus daripada mikrofon laptop, dan Anda bisa merekam di ruangan yang lebih tenang.

1. Buka alamat studio di browser ponsel (Chrome di Android, Safari di iPhone) lewat **HTTPS**, lalu masuk dengan
   password Operator. Sesi di browser itu bertahan 30 hari. Cara termudah: buka pesan Telegram "🎙️ Story siap direkam"
   dan ketuk **Buka Recording Gate ↗**.
2. Ketuk **Mulai merekam · Line N**.
3. Ketuk tombol bulat besar untuk mulai dan berhenti. Izinkan mikrofon saat browser bertanya.
4. Di layar ponsel, perekam ada di bawah teks Line. Gulir sampai teks dan tombol sama-sama terlihat sebelum mulai.
5. Biarkan layar tetap menyala dan jangan berpindah aplikasi saat merekam; browser ponsel bisa menghentikan mikrofon.

Take dari ponsel langsung muncul di Recording Gate yang terbuka di laptop, tanpa perlu refresh. Jadi Anda bisa merekam
di ponsel lalu mengklik **Lanjut ke Suara** di laptop.

Perekaman di browser butuh HTTPS. Kalau studio dibuka lewat `http://` dengan alamat IP, browser tidak mengizinkan
mikrofon dan muncul pesan "Browser ini tidak bisa merekam di halaman ini". Pakai alamat HTTPS studio, atau upload file
(lihat 12.6).

### 12.6 Upload dari aplikasi lain

Anda juga bisa merekam dengan aplikasi lain, misalnya perekam suara di ponsel atau Audacity di laptop, lalu meng-upload
hasilnya:

1. Buka teleprompter Line itu (klik teksnya di Recording Gate).
2. Klik **Upload file** di kotak **Take sebelumnya**, lalu pilih file-nya.
3. File diproses seperti take yang direkam di browser: dirapikan, diselaraskan, dan menggantikan take sebelumnya.

Ketentuannya:

- Format: MP3, WAV, M4A, WebM, OGG, atau FLAC. Studio mengenali format dari isi file, bukan dari namanya.
- Ukuran paling besar **20 MB**. WAV cepat besar (sekitar 10 MB per menit untuk stereo 48 kHz); kalau terlalu besar,
  ekspor sebagai MP3 atau M4A.
- Satu file untuk satu Line. Kalau Anda merekam banyak Line dalam satu file, potong dulu per Line di aplikasinya.
- Dari ponsel, file bisa langsung dipilih di browser ponsel lewat **Upload file**, tanpa memindahkannya ke laptop.

### 12.7 Arti "Timing perkiraan"

Captions butuh waktu setiap kata. Suara TTS sudah membawanya, tetapi rekaman Anda tidak. Karena itu setiap take dikirim
bersama teks Line ke layanan penyelarasan kata (ElevenLabs Forced Alignment, memakai key ElevenLabs Anda) untuk
menemukan kapan setiap kata diucapkan.

Kalau penyelarasan berhasil dan hasilnya meyakinkan, waktu itulah yang dipakai. Kalau tidak, studio membagi panjang take
ke setiap kata menurut jumlah hurufnya, dan take diberi badge **Timing perkiraan**: di daftar Line Recording Gate, di
teleprompter, dan di pesan "Take N tersimpan · X dtk · timing perkiraan". Arahkan kursor ke badge untuk melihat
penjelasannya.

Ini terjadi kalau:

- kata yang Anda ucapkan tidak cocok dengan naskah (ada yang dilewati, ditambah, atau diganti), atau ucapannya kurang
  jelas;
- ElevenLabs tidak bisa dihubungi atau menolak permintaan;
- Monthly Spending Limit sudah tercapai saat take disimpan.

Akibatnya hanya pada waktu Captions: kata bisa muncul sedikit terlalu cepat atau terlalu lambat. Suaranya sendiri tidak
berubah. Kalau Niche tidak memakai Captions, tanda ini bisa diabaikan. Take dengan Timing perkiraan tetap dihitung
terekam, jadi **Lanjut ke Suara** tetap bisa diklik.

Untuk memperbaikinya, klik **Rekam ulang** dan baca persis seperti naskah. Setiap take baru diselaraskan lagi.

**Biaya**: penyelarasan ditagih sekitar $0.20 per jam audio, dihitung per detik. Line 10 detik kira-kira $0.0006.
Penyelarasan tetap ditagih kalau hasilnya kurang meyakinkan, dan setiap rekam ulang ditagih lagi. Biaya ini tercatat
sebagai **Penyelarasan take** di **Total biaya** Production dan di bawah ElevenLabs di halaman **Pengeluaran**. Dry Run
tidak memanggil ElevenLabs dan tidak ditagih.

### 12.8 Mengubah Line yang sudah direkam

- **Sebelum Lanjut ke Suara**: buka teleprompter Line itu dan klik **Rekam ulang** atau **Upload file**. Teks Line tidak
  bisa diubah di sini.
- **Setelah Final Video jadi**: klik **Buka ulang** di halaman Final Video, pilih **Edit satu Line**, lalu Line Suara
  saya itu, dan isi **Teks baru** (lihat [bagian 6.3](#63-membuka-ulang-final-video-produksinomorbuka-ulang)). Production
  kembali ke Recording Gate, dan hanya Line itu yang perlu direkam ulang. Tidak ada biaya suara, hanya biaya
  penyelarasan yang sangat kecil. Setelah Anda klik **Lanjut ke Suara**, Final Video digabung ulang.

### 12.9 Kalau ada masalah

| Pesan atau gejala | Artinya dan solusinya |
|---|---|
| "Izin mikrofon ditolak. Buka pengaturan situs di browser, izinkan Mikrofon, lalu tekan rekam lagi." | Anda (atau browser) menolak izin mikrofon. Klik ikon gembok di samping alamat studio, ubah **Mikrofon** menjadi Izinkan, lalu rekam lagi. |
| "Tidak ada mikrofon yang terdeteksi. Sambungkan mikrofon, lalu coba lagi." | Browser tidak menemukan mikrofon. Sambungkan mikrofon atau headset, lalu coba lagi. |
| "Browser ini tidak bisa merekam di halaman ini. Perekaman butuh HTTPS dan browser yang mendukung MediaRecorder. Anda tetap bisa upload file." | Studio dibuka tanpa HTTPS, atau browsernya terlalu lama. Buka lewat alamat HTTPS dengan browser terbaru, atau upload file. |
| "Take ini tidak berisi suara. Periksa mikrofon." | Rekaman sunyi sama sekali, biasanya karena mikrofon yang salah terpilih atau di-mute. Take tidak disimpan. |
| "File lebih dari 20 MB." | Ekspor ulang sebagai MP3 atau M4A, atau potong per Line. |
| "File ini bukan audio yang didukung (MP3, WAV, M4A, WebM, OGG, FLAC)." | Simpan ulang file dalam salah satu format itu. |
| "Produksi ini tidak lagi menunggu di Recording Gate." | Recording Gate sudah dilewati atau Production dibatalkan. Take tidak bisa diganti lagi; pakai **Buka ulang** setelah Final Video jadi. |
| "Take tidak bisa disimpan. Coba lagi." | Ada masalah di server saat menyimpan. Coba lagi; kalau terus terjadi, lihat log server. |
| Badge **Di luar ±10%** | Total durasi meleset dari target. Rekam ulang dengan tempo lain, atau lanjut saja (lihat 12.2). |
| Badge **Timing perkiraan** | Lihat [bagian 12.7](#127-arti-timing-perkiraan). |

---

## 13. Provider Account: beberapa akun per provider

Sebuah **Provider Account** adalah satu set kredensial bernama yang tersimpan untuk satu provider: API key-nya, ditambah
region untuk Azure Speech. Setiap provider di tab **API Keys** bisa menyimpan beberapa akun, misalnya "Pribadi" dan
"Kantor". Tepat satu akun per provider yang **Aktif**, dan semua panggilan ke provider itu memakai akun aktif. Token
langganan Claude juga disimpan sebagai akun, di tab **Claude** (lihat [bagian 10.1](#101-menghubungkan-langganan)).
Telegram tetap satu bot saja.

Gunanya: pindah ke akun lain saat saldo satu akun habis atau batas pemakaiannya tercapai, tanpa mengetik ulang key.

Hanya Anda yang memindahkan akun. Studio **tidak pernah** pindah akun atau provider sendiri, baik saat kredit habis,
batas pemakaian tercapai, maupun saat ada error.

### 13.1 Melihat akun

Buka **Pengaturan**, tab **API Keys** (`/pengaturan`).

- Provider dengan **satu akun** tampil sebagai satu baris, misalnya "1 akun · Utama · gambar & video generatif", dengan
  key tersamar dan badge-nya. Klik **Kelola akun** untuk membuka daftar akunnya. Provider tanpa akun menampilkan tombol
  **Isi**: key yang disimpan di situ menjadi akun **Utama**.
- Provider dengan **beberapa akun** langsung tampil sebagai kelompok: nama provider, jumlah akun, tombol **Tambah
  akun**, lalu satu baris per akun.

Setiap baris akun menampilkan nama akun, key tersamar, "Ditambahkan <tanggal>" (dengan region untuk Azure), dan badge:

| Badge | Artinya |
|---|---|
| **Aktif** | Akun ini yang dipakai sekarang. |
| **Valid** | Key berhasil dites saat disimpan. |
| **Kuota …%** | Key berlaku, tetapi saat dites 80% atau lebih kuotanya sudah terpakai (ElevenLabs), atau kuota harian YouTube sudah habis. |
| **Tidak terbaca** | Key tersimpan tetapi tidak bisa dibuka lagi oleh studio. Simpan ulang dengan **Ganti key**. |

Key yang sudah tersimpan sebelum fitur akun ada otomatis menjadi akun aktif bernama **Utama**. Tidak ada yang perlu
diisi ulang.

### 13.2 Menambah akun

1. Klik **Kelola akun** di baris provider (atau langsung **Tambah akun** kalau daftar akunnya sudah terbuka).
2. Klik **Tambah akun**. Form **Akun baru · <provider>** terbuka.
3. Isi **Nama akun** (hanya untuk Anda, misalnya Pribadi atau Kantor, paling banyak 40 karakter). Nama tidak boleh sama
   dengan akun lain di provider yang sama, besar-kecil huruf tidak dibedakan.
4. Tempel key di **API key**. Untuk Azure Speech, isi juga **Region**.
5. Klik **Tes & simpan**.

Key dites ke provider sebelum disimpan, sama seperti di setup:

- Kalau benar, muncul "Akun <nama> valid dan tersimpan (terenkripsi)."
- Kalau ditolak, muncul "<provider> menolak API key ini (…). Tidak ada yang disimpan."
- Kalau provider tidak bisa dihubungi, muncul "<provider> tidak bisa dihubungi (…). API key belum disimpan, coba lagi."

Akun pertama sebuah provider langsung aktif. Akun berikutnya disimpan tidak aktif sampai Anda mengaktifkannya.

### 13.3 Mengaktifkan, mengganti, dan menghapus akun

| Tombol | Hasilnya |
|---|---|
| **Aktifkan** (atau klik lingkaran di kiri baris) | Akun itu menjadi aktif. Muncul "Akun <nama> aktif. Panggilan <provider> berikutnya memakai akun ini." Berlaku untuk panggilan berikutnya, juga di Production yang sedang berjalan. Panggilan yang sudah berjalan diselesaikan dengan akun lama. |
| **Ganti key** | Mengganti nama akun, dan kalau diisi, key-nya. Key baru dites dulu sebelum disimpan. Kosongkan kolom key kalau hanya mengganti nama. |
| Ikon tempat sampah | Meminta konfirmasi "Hapus akun <nama>? API key-nya dihapus dari studio.", lalu **Hapus** atau **Batal**. |

Akun aktif tidak bisa dihapus selama provider itu masih punya akun lain: muncul "Akun aktif tidak bisa dihapus selama
masih ada akun lain. Aktifkan akun lain dulu." Akun terakhir boleh dihapus, tetapi setelah itu model provider tersebut
tidak bisa dipakai sampai Anda menambah akun lagi.

Akun aktif berlaku untuk semua Niche. Tidak ada pilihan akun per Niche atau per Production. Di Niche editor, judul
kelompok model menyebut akun yang aktif, misalnya "fal.ai · akun aktif: Kantor" (lihat
[bagian 3.2](#32-tab-gaya--suara-nichenomorgaya-suara)).

### 13.4 Saat kredit akun habis

Kalau provider menolak permintaan karena saldo atau kredit akun aktifnya habis, misalnya fal.ai "Exhausted balance",
prepaid Google yang kosong atau batas belanja Google, saldo Anthropic (backend API key) yang habis, atau kuota
ElevenLabs:

- Production berhenti di langkah itu dengan badge **Kredit habis**. Tidak ada percobaan ulang otomatis, jadi tidak ada
  panggilan yang terbuang.
- Kotak di halaman Production berjudul, misalnya, "fal.ai: saldo akun “Pribadi” habis". Di bawahnya ada pesan dari
  provider dan tempat berhentinya, misalnya "langkah: storyboard · Scene 4 dari 9".
- Telegram mengirim "⛔ Kredit habis" dengan provider, akun, dan tombol **Coba lagi** (lewat pilihan **Produksi gagal**).
- Studio tidak pindah akun atau provider sendiri.

Yang perlu Anda lakukan:

1. Isi saldo akun itu di situs provider, **atau** buka **Pengaturan → API Keys** (tombol **Buka API Keys** di kotak itu)
   dan klik **Aktifkan** di akun lain.
2. Kembali ke Production dan klik **Coba lagi dari <langkah>**, atau **Coba lagi** di Telegram.

Production lanjut dari Scene dan langkah yang sama dengan akun yang aktif saat itu. Still dan klip yang sudah jadi tidak
dibuat atau ditagih ulang.

Batas per menit atau per hari dari provider (rate limit) bukan "Kredit habis": studio tetap mencoba lagi sendiri (lihat
[bagian 8.2](#82-provider-sedang-bermasalah-atau-membatasi-permintaan)). Batas pemakaian langganan Claude juga bukan:
Production dijeda dan lanjut sendiri (lihat [bagian 10.3](#103-saat-kuota-langganan-habis)).

---

## 14. Google Gemini

Kalau Anda berlangganan **Google AI Pro**, studio bisa membuat still dan Motion Clip dengan Google Gemini, dibayar dari
kredit bulanan Google, bukan dari saldo fal.ai:

- **Nano Banana 2** membuat still dan still dengan Character (paling banyak 4 Character Reference).
- **Omni Flash** membuat Motion Clip dari still Scene.

Google AI Pro memberi **kredit "GenAI and Cloud" $10 per bulan** lewat Google Developer Program. Kredit ini bisa membayar
Gemini API. Kredit Flow dan aplikasi Gemini tidak bisa dipakai, karena keduanya tidak punya API. Kredit selamat datang
Google Cloud $300 juga tidak berlaku untuk Gemini API. Model gambar dan video Gemini tidak punya tier gratis.

Semua fakta Google di bab ini dibaca dari dokumentasi resmi Google pada **2026-12-06**
([gemini-media.md](research/gemini-media.md)). Studio belum pernah dicoba dengan key Google sungguhan. Yang belum pasti
ditandai **Belum dipastikan**. Nama menu di situs Google bisa berbeda dari yang tertulis di sini.

### 14.1 Menghubungkan Google AI Pro ke Google Developer Program

1. Buka halaman Google Developer Program (developers.google.com/program), masuk dengan akun Google yang berlangganan
   Google AI Pro, lalu bergabung dengan program itu.
2. Di halaman paket dan manfaat program (developers.google.com/program/plans-and-pricing), cari manfaat "$10 GenAI and
   Cloud monthly credit" untuk Google AI Pro, lalu klaim kreditnya ke akun penagihan (billing account) Google Cloud Anda.

**Belum dipastikan**: langkah dan nama tombol persisnya untuk mengklaim kredit. Langkah di atas mengikuti halaman paket
program, bukan percobaan sungguhan.

### 14.2 Memeriksa kredit $10 di Google Cloud

Buka Google Cloud Console (console.cloud.google.com), pilih menu **Billing** untuk akun penagihan yang menerima kredit,
lalu buka bagian **Credits**. Kredit Developer Program seharusnya tercantum di sana dengan sisa saldonya.

Studio tidak bisa membaca sisa kredit ini, karena Google tidak menampilkannya lewat Gemini API. Halaman **Pengeluaran**
mencatat biaya Google dengan harga daftar, jadi gunakan Google Cloud Console untuk melihat sisa kredit yang sebenarnya.

### 14.3 Kemungkinan harus isi saldo prabayar dulu

Dokumentasi penagihan Google menyebut bahwa pengguna prabayar (prepay) harus membeli saldo prabayar dulu sebelum kredit
Google Cloud yang memenuhi syarat dipakai. Setelah itu kredit dipakai lebih dulu, baru saldo prabayar.

**Belum dipastikan**:

- apakah kredit Developer Program termasuk kredit yang "memenuhi syarat",
- berapa pembelian saldo prabayar minimum.

Keduanya diperiksa saat uji coba langsung dengan key sungguhan. Kalau Google meminta isi saldo prabayar sebelum Gemini
API bisa dipakai, isi jumlah terkecil yang diizinkan.

Saat saldo prabayar Google habis, Google menolak permintaan dan Production berhenti dengan **Kredit habis** (lihat
[bagian 13.4](#134-saat-kredit-akun-habis)). Batas belanja (spend cap) yang tercapai juga dianggap kredit habis.

### 14.4 Membuat API key Gemini

1. Buka Google AI Studio (aistudio.google.com) dengan akun Google yang sama, lalu buka menu **API keys**.
2. Buat API key baru di project Google Cloud yang tertaut ke akun penagihan dengan kredit tadi.
3. Salin key-nya.

Google menyebut bahwa sejak 2026-05-28 key baru adalah "auth key", dan Gemini API menolak key standar yang tidak
dibatasi (unrestricted). Kalau studio menolak key Anda, periksa pengaturan key di AI Studio. **Belum dipastikan**: pesan
persis yang muncul untuk key seperti itu.

### 14.5 Menambahkan key sebagai Provider Account

1. Buka **Pengaturan → API Keys**. Cari baris **Google Gemini** ("Gambar & Motion Clip (Nano Banana 2, Omni
   Flash) · kredit Google AI Pro $10/bln").
2. Kalau belum ada akun, klik **Isi**, tempel key, lalu **Tes & Simpan**. Key menjadi akun **Utama**. Untuk akun Google
   kedua, klik **Kelola akun**, lalu **Tambah akun** (lihat [bagian 13.2](#132-menambah-akun)); kolom key-nya bertanda
   "AIza…".
3. Studio mengetes key dengan panggilan yang tidak membuat apa pun (daftar model Gemini). Key yang ditolak tidak
   disimpan.

Google Gemini tidak wajib. Tanpa key Google, model Google tetap tampil di Niche editor tetapi tidak bisa dipilih.

### 14.6 Memilih Nano Banana 2 dan Omni Flash per Niche

Buka Niche, tab **Gaya & Suara** (lihat [bagian 3.2](#32-tab-gaya--suara-nichenomorgaya-suara)):

| Kolom | Pilihan Google | Harga daftar (2026-12-06) |
|---|---|---|
| **Model gambar** | **Nano Banana 2** (1K) | $0.067 per still, sekitar $0.67 per video (10 still) |
| | **Nano Banana 2 · hemat** (0.5K, di-upscale ke 1080×1920) | $0.045 per still, sekitar $0.45 per video |
| **Model video (Motion Clip)** | **Omni Flash 360p** | $0.023 per detik, sekitar $0.12 per klip 5 detik |
| | **Omni Flash 720p** | $0.07 per detik, sekitar $0.35 per klip 5 detik |

Klik **Simpan**. Pilihan ini hanya berlaku untuk Niche itu: Niche lain boleh tetap memakai fal.ai. Klip Omni Flash dibuat
sepanjang Scene, dibulatkan ke atas ke detik penuh, paling pendek 3 dan paling panjang 15 detik, jadi Anda hanya
membayar detik yang dipakai. Still dan klip Google melewati Quality Check, Storyboard Gate, percobaan ulang, dan
penggabungan yang sama seperti fal.ai.

Model gambar dan model video boleh dari provider berbeda, misalnya Nano Banana 2 untuk still dan Seedance 1.0 Pro Fast
untuk Motion Clip. Dengan Nano Banana 2 dan Omni Flash (atau tanpa Motion Clip), Niche itu tidak butuh akun fal.ai.

### 14.7 Berapa video yang dibayar kredit $10

Dengan harga daftar per 2026-12-06, untuk video dengan 10 still (3 dengan Character):

| Setelan | Per video | Kredit $10 cukup untuk |
|---|---|---|
| Nano Banana 2 (1K), semua Scene Animated Still | $0.67 | sekitar **15 video** |
| Nano Banana 2 · hemat (0.5K), semua Scene Animated Still | $0.45 | sekitar 22 video |
| Nano Banana 2 (1K) + 3 klip Omni Flash 360p 5 detik | $1.02 | sekitar 9 video |
| Nano Banana 2 · hemat (0.5K) + 3 klip Omni Flash 360p 5 detik | $0.80 | sekitar 12 video |
| Nano Banana 2 (1K) + 3 klip Omni Flash 720p 5 detik | $1.72 | sekitar 5 video |

Still yang dibuat ulang karena Quality Check dan Character Reference baru ikut memakai kredit, jadi jumlah sebenarnya
bisa lebih sedikit. Setelah kredit habis, Google lebih mahal daripada setelan fal.ai murah ($0.29 / $0.61 per video,
lihat [bagian 11.2](#112-model-gambar-dan-video-murah)). Pindahkan Niche ke model fal.ai sampai kredit bulan berikutnya
masuk.

## 15. Runware

**Runware** menjual model gambar dan video yang sama keluarganya dengan fal.ai, dengan harga lebih murah. Niche baru
memakai Runware:

- **Seedream 5.5** membuat still dan still dengan Character (paling banyak 10 Character Reference) dalam satu model.
- **Seedance 1.0 Pro Fast** (720p) membuat Motion Clip dari still Scene.

Runware tidak berlangganan. Anda mengisi saldo dulu, dan setiap gambar atau klip memotong saldo itu.

Fakta Runware di bab ini dibaca dari dokumentasi resmi Runware pada **2026-12-07**
([rewind-runware.md](research/rewind-runware.md)). Studio belum pernah dicoba dengan key Runware sungguhan. Nama menu di
situs Runware bisa berbeda dari yang tertulis di sini.

### 15.1 Mendaftar dan kredit uji coba $2

1. Buka runware.ai, lalu daftar (Sign up).
2. Daftar dengan **email kantor** (bukan Gmail atau email gratis lain) untuk mendapat **kredit uji coba $2**, tanpa kartu
   kredit. Kredit ini cukup untuk mencoba beberapa video.

### 15.2 Isi saldo dan isi saldo otomatis

- Isi saldo **mulai $20**. Saldo tidak kedaluwarsa, dan tidak ada biaya bulanan.
- **Isi saldo otomatis** (auto top-up) juga mulai $20. Anda bisa memberi batas isi saldo otomatis per bulan, juga mulai
  $20.
- Runware mengirim email saat saldo turun di bawah 10% dari isi saldo terakhir.
- Pengembalian dana, kalau ada, hanya berupa kredit Runware.

Saat saldo habis, Runware menolak permintaan, dan Production berhenti dengan **Kredit habis** (lihat
[bagian 13.4](#134-saat-kredit-akun-habis)). Isi saldo, atau aktifkan akun Runware lain, lalu klik **Coba lagi**.

### 15.3 Membuat API key dan menambahkannya di Pengaturan

1. Di dashboard Runware, buka menu **API Keys**, lalu buat key baru. Salin key-nya.
2. Di studio, buka **Pengaturan → API Keys**. Cari baris **Runware** ("Gambar (Seedream) & Motion Clip (Seedance,
   Kling) · saldo prabayar").
3. Kalau belum ada akun, klik **Isi**, tempel key, lalu **Tes & Simpan**. Key menjadi akun **Utama**. Untuk akun Runware
   kedua, klik **Kelola akun**, lalu **Tambah akun** (lihat [bagian 13.2](#132-menambah-akun)).
4. Studio mengetes key dengan panggilan yang tidak membuat apa pun dan tidak memotong saldo (membaca data akun). Key
   yang ditolak tidak disimpan.

Runware tidak wajib. Tanpa akun Runware, model Runware tetap tampil di Niche editor dengan grup yang tidak bisa dipilih,
dan Production di Niche yang memakainya berhenti dengan pesan "no Runware API key is saved".

### 15.4 Memilih model Runware di Niche

Buka Niche, tab **Gaya & Suara** (lihat [bagian 3.2](#32-tab-gaya--suara-nichenomorgaya-suara)). Grup **Runware** ada
paling atas di kedua daftar model:

| Kolom | Pilihan Runware | Harga daftar (2026-12-07) |
|---|---|---|
| **Model gambar** | **Seedream 5.5** (default) | $0.02 per still 1080×1920, ditambah $0.008 per Character Reference; sekitar $0.25 per video |
| | **Seedream 5.0 Flash · hemat** | $0.0193 per still, Character Reference gratis; sekitar $0.19 per video |
| **Model video (Motion Clip)** | **Seedance 1.0 Pro Fast · 720p** (default) | $0.0206 per detik, sekitar $0.10 per klip 5 detik |
| | **Kling 2.5 Turbo** (Standard) | $0.042 per detik, $0.21 per klip 5 detik |

Klik **Simpan**. Pilihan ini hanya berlaku untuk Niche itu. Niche yang sudah ada sebelum pembaruan ini tetap memakai
model yang dipilihnya.

- Klip **Seedance** dibuat sepanjang Scene, dibulatkan ke atas ke detik penuh, paling panjang 12 detik, jadi Anda hanya
  membayar detik yang dipakai.
- **Kling 2.5 Turbo** hanya membuat klip 5 atau 10 detik. Scene yang lebih panjang dari 5 detik memakai klip 10 detik,
  dan sisanya dipotong saat penggabungan.
- Studio mencatat biaya yang dilaporkan Runware untuk setiap gambar dan klip. Kalau Runware tidak melaporkannya, harga
  daftar di atas yang dicatat.
- Motion Clip Runware dibuat di latar belakang, dan studio menanyakan hasilnya setiap 5 detik. Kalau sambungan ke Runware
  putus, atau Runware sedang gangguan (error 5xx), studio menanyakan klip yang sama lagi, tidak mengirimnya ulang, jadi
  satu klip tidak pernah dibayar dua kali. Klip yang belum selesai dalam 10 menit dicoba lagi nanti, dan percobaan itu
  menanyakan klip yang sama.
- Still Runware diperlakukan sama: kalau sambungan putus saat still dibuat, studio menanyakan still itu, tidak membuatnya
  ulang. Still yang belum selesai dalam 5 menit dicoba lagi nanti dengan still yang sama.

**Biaya per video** dengan harga daftar, untuk 10 still (3 dengan Character, masing-masing 2 Character Reference), dan
untuk 10 still ditambah 3 Motion Clip 5 detik:

| Setelan | Still saja | Dengan 3 Motion Clip |
|---|---|---|
| fal.ai FLUX.2 Dev + Seedance (default sebelum Runware) | $0.29 | $0.61 |
| Runware Seedream 5.5 + Seedance | $0.25 | $0.56 |
| Runware Seedream 5.0 Flash + Seedance | $0.19 | $0.50 |
| Google 0.5K + Omni Flash 360p | $0.45 | $0.80 |

Dengan Kling 2.5 Turbo sebagai ganti Seedance, 3 klip 5 detik menambah $0.63, bukan $0.31.

### 15.5 Workspace yang tidak dipakai 6 bulan

Setelah **6 bulan tanpa aktivitas**, workspace Runware **kehilangan API key-nya**, dan isi saldo otomatis dimatikan.
Catatan ini juga tampil di bawah grup Runware di Pengaturan → API Keys. Kalau itu terjadi, Production berhenti karena key
ditolak. Buat key baru di runware.ai, lalu ganti key akun itu di Pengaturan (lihat
[bagian 13.3](#133-mengaktifkan-mengganti-dan-menghapus-akun)).

---

## 16. LLM Custom: model bahasa Anda sendiri

**LLM Custom** adalah model bahasa yang Anda jalankan sendiri, di server Anda, dan dipanggil studio lewat endpoint yang
kompatibel dengan OpenAI. Di **Pengaturan → Claude & LLM** (`/pengaturan/claude`) Anda memilih, per tugas, apakah Claude
atau LLM Custom yang mengerjakannya:

| Tugas | Isinya | Bisa LLM Custom? |
|---|---|---|
| **Penulisan** | Menulis Story, mengecek Story, menyesuaikan durasi Story, Publish Kit. | Ya. |
| **Quality Check** | Menilai still dan Motion Clip. | Ya, dengan model yang bisa membaca gambar (model vision, mis. `qwen3-vl`). Diuji dulu dengan gambar kecil, lihat bagian 16.5. |
| **Riset tren** | Mencari Idea dari web. | **Tidak.** Selalu Claude, karena butuh web search yang tidak dimiliki LLM Custom. |

Kedua tugas memakai Claude sampai Anda menggantinya. Studio tidak pernah berpindah sendiri antara Claude dan LLM Custom:
kalau server Anda mati, langkahnya dicoba ulang lalu berhenti, tidak diam-diam pindah ke Claude. Alasannya dicatat di
[ADR-0008](adr/0008-language-model-per-task.md).

### 16.1 Server yang bisa dipakai

Server apa pun yang melayani `POST /v1/chat/completions` ala OpenAI **dan** mendukung keluaran JSON schema
(`response_format: {"type": "json_schema", ...}`). Setiap langkah Penulisan meminta jawaban JSON dengan schema tertentu;
server yang mengabaikan schema itu akan sering gagal.

| Server | Base URL biasanya | Catatan |
|---|---|---|
| **vLLM** | `http://<alamat>:8000/v1` | `vllm serve <model>`; JSON schema lewat guided decoding. |
| **Ollama** (endpoint OpenAI) | `http://<alamat>:11434/v1` | Pakai endpoint `/v1`, bukan `/api/chat`. Nama model persis seperti di `ollama list`, mis. `qwen3:32b`. |
| **llama.cpp server** | `http://<alamat>:8080/v1` | `llama-server -m <file.gguf>`. |
| **LM Studio** | `http://<alamat>:1234/v1` | Nyalakan server lokal di tab Developer. |

**Belum dipastikan:** studio belum pernah dicoba dengan server-server ini sungguhan. Saat akun disimpan, studio sendiri
menguji apakah server mendukung JSON schema (bagian 16.3), jadi server yang tidak cocok ketahuan sebelum dipakai.

Model kecil kadang menjawab di luar format. Studio mencoba lagi beberapa kali seperti kegagalan provider lain. Kalau
masih gagal, pakai model yang lebih besar atau kembalikan Penulisan ke Claude.

### 16.2 `localhost` di dalam Docker

Studio berjalan di dalam container Docker. Di dalam container, `localhost` berarti **container itu sendiri**, bukan mesin
tempat Docker berjalan. Jadi:

- **Server LLM di mesin yang sama dengan studio:** pakai `http://host.docker.internal:<port>/v1`. File
  `docker-compose.yml` studio sudah memetakan nama itu ke mesin host. Server LLM-nya juga harus mendengarkan di alamat yang
  bisa dijangkau container, bukan hanya `127.0.0.1` (mis. vLLM `--host 0.0.0.0`, Ollama `OLLAMA_HOST=0.0.0.0`,
  llama.cpp `--host 0.0.0.0`, LM Studio "Serve on Local Network").
- **Server LLM di mesin lain:** pakai alamat mesin itu, mis. `http://10.0.0.5:8000/v1`. Alamat jaringan lokal dan privat
  boleh, karena server itu milik Anda.
- `http://localhost:...` hanya benar kalau studio dijalankan tanpa Docker di mesin yang sama.

Kalau server memakai API key, isi di form akun. Kalau tidak, biarkan kosong; studio lalu tidak mengirim header
`Authorization`.

### 16.3 Menambah akun LLM Custom

1. Buka **Pengaturan → API Keys**, grup **LLM Custom**, lalu **Tambah akun**.
2. Isi **nama** (mis. `Server rumah`), **base URL**, **nama model** persis seperti yang didaftarkan server, dan API key
   kalau perlu. `/v1` ditambahkan otomatis kalau tidak ada.
3. Klik **Tes & simpan**. Studio menguji server dulu: daftar modelnya harus memuat model itu, lalu satu jawaban JSON kecil
   lewat JSON schema. Kalau server tidak bisa dihubungi, menolak key, tidak punya model itu, atau tidak menjawab dengan
   JSON schema, tidak ada yang disimpan dan pesannya menjelaskan sebabnya.

Seperti provider lain, Anda bisa menyimpan beberapa akun dan mengaktifkan salah satunya (bagian 13). Tugas yang memakai
LLM Custom selalu memakai **akun yang aktif** saat langkahnya berjalan.

### 16.4 Memindahkan Penulisan ke LLM Custom

1. Buka **Pengaturan → Claude & LLM**. Kartu **Model per tugas** ada di atas kartu Claude.
2. Di baris **Penulisan**, pilih **LLM Custom**. Pilihan ini nonaktif dengan tulisan "Tambahkan akun LLM Custom di
   Pengaturan → API Keys" selama belum ada akun yang disimpan.

Pilihan berlaku mulai **langkah berikutnya**, juga untuk Production yang sedang berjalan. Production tidak menyimpan
salinan pilihan ini. Mengembalikan ke **Claude** juga langsung berlaku untuk langkah berikutnya.

Baris **Riset tren** selalu bertuliskan **Selalu Claude**.

### 16.5 Memindahkan Quality Check ke LLM Custom

Quality Check mengirim still, atau beberapa frame Motion Clip, sebagai gambar. Jadi modelnya harus bisa **membaca gambar**
(model vision, mis. `qwen3-vl-32b`, `gemma3`, `llava`), dan servernya harus menerima gambar di pesan chat
(`image_url` berisi data URL base64). Model teks biasa tidak bisa.

1. Di kartu **Model per tugas**, baris **Quality Check**, pilih **LLM Custom**.
2. Studio langsung menguji akun yang aktif: satu gambar kecil (kotak merah di latar putih) dengan pertanyaan Quality Check
   yang sama seperti untuk Claude. Selama pengujian tertulis "Mengetes dengan gambar kecil…".
3. Kalau model menjawab dengan penilaian yang valid, pilihan disimpan dan berlaku mulai langkah berikutnya.
4. Kalau model menolak gambar, server gagal, atau jawabannya bukan penilaian, Quality Check **tetap memakai Claude** dan
   muncul peringatan merah "LLM Custom belum dipakai untuk Quality Check": "“<nama>” (<model>) menolak gambar uji: model ini
   tidak bisa membaca gambar. Quality Check tetap memakai Claude.", diikuti pesan server.

Pengujian hanya dijalankan saat Anda memilih LLM Custom. Kalau nanti Anda mengaktifkan akun LLM Custom lain, akun itu
**tidak** diuji ulang; pilih **Claude** lalu **LLM Custom** lagi untuk mengujinya.

Penulisan dan Quality Check dipilih terpisah: Quality Check bisa di LLM Custom sementara Penulisan tetap di Claude, atau
sebaliknya.

### 16.6 Biaya

Panggilan LLM Custom dicatat di Pengeluaran dengan biaya **$0** di bawah provider LLM Custom, bersama jumlah token prompt
dan jawabannya. Panggilan ini tidak menambah Video Budget maupun Monthly Spending Limit, dan tidak pernah ditahan oleh
Monthly Spending Limit. Listrik dan GPU server Anda tentu tidak tercatat.

Kuota langganan Claude yang habis tidak menjeda langkah yang dikerjakan LLM Custom.

### 16.7 Kalau ada masalah

| Gejala | Artinya dan solusinya |
|---|---|
| Gagal dengan **LLM Custom “<nama>” tidak bisa dihubungi: …** | Server mati, alamatnya salah, atau terlalu lama menjawab (batas 10 menit per panggilan). Studio sudah mencoba ulang beberapa kali. Nyalakan server (cek juga bagian 16.2), lalu **Coba lagi**. |
| Gagal dengan **LLM Custom “<nama>” menjawab bukan JSON yang valid** | Model menjawab di luar schema berulang kali. Pakai model yang lebih besar atau yang mendukung JSON schema, atau kembalikan Penulisan ke Claude, lalu **Coba lagi**. |
| Gagal dengan **LLM Custom “<nama>” menolak API key** | Key di akun salah atau server meminta key. Perbarui akun di **Pengaturan → API Keys**, lalu **Coba lagi**. |
| Gagal dengan **LLM Custom “<nama>” gagal menjawab: 400 …** saat Quality Check | Model atau server menolak permintaan, biasanya karena tidak menerima gambar (mis. akun aktif diganti ke model teks). Ini tidak dicoba ulang. Pindahkan Quality Check ke Claude, atau aktifkan akun dengan model vision, lalu **Coba lagi**. |
| Akun LLM Custom terakhir tidak bisa dihapus: "Pindahkan Penulisan/Quality Check ke Claude dulu" | Masih ada tugas yang memakai LLM Custom. Pilih **Claude** di **Pengaturan → Claude & LLM**, lalu hapus akunnya. |

---

## 17. Coded Scenes: visual tanpa biaya dari Claude

Biasanya setiap Scene butuh gambar dan video berbayar. Dengan **Coded Scenes**, Claude menulis setiap Scene sebagai
animasi 3D (teks bergerak, partikel, gerak kamera), dan studio merender sendiri menjadi video di server. Anda hanya
butuh langganan Claude: kalau suara memakai Azure Speech (gratis) dan musik dari library lokal, satu video berbiaya
**$0**. Tidak ada panggilan ke model gambar, model video, atau ElevenLabs.

### 17.1 Memilih Coded untuk sebuah Niche

Di editor Niche, bagian **Sumber visual** punya dua pilihan: **Gambar & video AI** (gambar dan video dari model, seperti biasa)
dan **Coded (Claude)**. Satu Niche memakai salah satunya untuk semua Scene; keduanya tidak bisa dicampur dalam satu
Production.

- Pilihan model gambar dan video disembunyikan untuk Niche Coded.
- Perkiraan biaya per video tampil **$0** kalau suara dan musiknya gratis.
- Character tetap ada, tapi tampil sebagai bentuk sederhana (figur low-poly, siluet, ikon, atau nama dengan warna).
  Tidak ada Character Reference yang dibuat.
- Mengganti sumber visual hanya berlaku untuk Production yang dimulai sesudahnya. Production yang sedang berjalan tidak
  berubah.

### 17.2 Coded Look dan aset

**Coded Look** adalah gaya yang dipakai semua Scene satu Niche, supaya video terlihat konsisten: palet (latar, utama,
aksen, teks), font dari set yang tersedia, gaya latar (gradient, grid, particles, fog, solid), dan energi kamera
(**Tenang**, **Sedang**, **Dinamis**). Mulai dari salah satu preset, ubah sesuka Anda, dan lihat contoh langsungnya di
editor sebelum membuat video.

**Aset Niche** adalah logo, gambar, atau model 3D (`.glb`) milik Anda, masing-masing dengan deskripsi singkat, yang boleh
dipakai Claude di Scene. Format yang diterima: PNG, JPG, SVG, dan GLB, maksimal 20 MB per file.

- Kartu **Aset Niche** ada di tab *Gaya & Suara* (hanya untuk Niche Coded). Klik **Unggah aset** atau seret file ke kotak
  putus-putus, tulis deskripsi singkat (wajib, misalnya "Logo kanal, putih, pojok kanan atas"), lalu **Unggah**. File
  lain, atau yang lebih dari 20 MB, ditolak dengan pesan yang jelas.
- Claude hanya melihat nama, jenis, dan deskripsi aset, lalu memakainya di Scene yang cocok. Renderer hanya memberi
  Scene aset yang disebut namanya di kodenya.
- **Hapus** langsung menghapus aset yang tidak dipakai. Kalau aset dipakai Produksi yang belum selesai (tandanya
  "Dipakai Produksi berjalan"), Anda diperingatkan dulu dan harus memilih **Tetap hapus**.

### 17.3 Scene Brief di Storyboard Gate

Untuk Niche Coded, Storyboard Gate menampilkan satu **Scene Brief** per Scene, bukan gambar. Brief berisi ide visual,
kata di layar (paling banyak 6 kata per blok), gerak kamera, dan bagian Scene Kit yang dipakai. Semua Brief ditulis
Claude sekaligus supaya antar-Scene mengalir.

- **Simpan Brief** setelah mengedit teks Brief: tanpa panggilan Claude.
- **Tulis ulang semua Brief** meminta Claude mengulang semuanya (edit Anda ikut diganti).
- Brief yang Anda setujui adalah bahan Claude menulis kode tiap Scene.

### 17.4 Claude menulis dan memeriksa tiap Scene

Setelah Storyboard disetujui, langkah **Coded Scenes** (Visuals) berjalan: Claude menulis kode tiap Scene dari Brief-nya,
sepanjang suara Scene itu, satu Scene per giliran. Halaman Produksi menunjukkan keadaan tiap Scene: **Menulis**,
**Memeriksa**, **Memperbaiki 1/2**, **Siap**, atau **Title Card**.

Setiap Scene diperiksa otomatis pada 3 gambar cuplikan: bingkai kosong, teks terpotong atau bertumpuk, galat render, dan
kecocokan dengan Brief. Kalau gagal, Scene dikembalikan ke Claude beserta alasannya, **paling banyak dua kali**. Kalau
masih gagal, Scene menjadi **Title Card** (kata kunci Scene di atas latar bergerak, tanpa Claude) dan diberi tanda,
sehingga video tetap selesai dan Anda tahu Scene mana yang perlu dilihat.

### 17.5 Coded Scenes Gate (`/produksi/<nomor>/coded`)

Setelah semua Scene siap, Production berhenti di **Coded Scenes Gate**. Setiap Scene diputar langsung di browser, lengkap
dengan suaranya, dalam bingkai tertutup (sandbox) yang tidak bisa menjangkau sesi atau jaringan Anda.

- Klik sebuah Scene di daftar untuk memutarnya; geser penggeser waktu untuk memeriksa satu momen. **Putar semua**
  memutar semua Scene berurutan.
- Di daftar, tiap Scene menampilkan jumlah panggilan Claude-nya (mis. `5 panggilan`) dan keadaannya (**Siap**,
  **Siap · direvisi**, **Title Card**). Di bar atas, **Panggilan Claude** menunjukkan panggilan otomatis Production
  terhadap batasnya, mis. `15 / 30`.
- **Setujui semua & render** meneruskan Production ke langkah Render. MP4 final baru dibuat sesudah itu.
- Autopilot untuk gate ini diatur per Niche, di tab **Review Gate**.
- Dari Telegram, tiap Scene dikirim sebagai pratinjau 480p dengan tombol **Setujui semua** dan **Revisi di web**.

**Revisi satu Scene.** Pilih Scene, lalu di panel **Revisi Scene**:

| Tindakan | Hasilnya |
|---|---|
| Tulis **Instruksi revisi** (mis. "kamera lebih pelan", "warna latar biru"), klik **Kirim revisi** | Claude mengubah Scene itu saja, dari kode yang sekarang ditambah instruksi Anda. |
| **Tulis ulang dari Brief** | Claude menulis Scene itu dari nol berdasarkan Brief-nya. |
| **Jadikan Title Card** | Scene menjadi Title Card dari kata di Brief-nya, tanpa Claude. Jalan keluar untuk Scene yang buruk. |

Revisi berjalan di latar belakang; gate tetap menunggu dan baru bisa disetujui setelah revisinya selesai (halaman
memperbarui diri). Scene hasil revisi diperiksa lagi seperti biasa (lint, Quality Check, dan perbaikan paling banyak dua
kali) sebelum ditampilkan; kalau tetap gagal, ia menjadi Title Card bertanda. Scene lain tidak disentuh. Kalau revisi tidak
bisa dilakukan (mis. Claude gagal), Scene kembali seperti semula dan alasannya tercatat.

**Riwayat** di panel mencatat tiap perubahan Scene itu: jam, instruksi, dan hasilnya (**Lolos QC**, **Title Card**, atau
**Gagal**).

### 17.6 Membuka ulang Production Coded

Production Coded yang sudah selesai bisa dibuka ulang (lihat [bagian 6.3](#63-membuka-ulang-final-video-produksinomorbuka-ulang))
untuk memperbaiki satu Scene: pilih **Ulangi visual Scene**, pilih **Scene**, dan isi **Arahan** sebagai instruksi revisi
(kosong berarti ditulis ulang dari Brief). Hanya Scene itu yang ditulis ulang oleh Claude dan dirender ulang; Scene lain
dipakai apa adanya, lalu Final Video digabung ulang. Gate dilewati sendiri. Biayanya tetap $0 di langganan. Line tidak
bisa diedit di Production Coded, karena Scene-nya ditulis untuk panjang suara yang ada.

### 17.7 Render

Langkah **Render** membuat MP4 tiap Scene pada resolusi penuh (1080 px di sisi pendek, 30 fps), di latar belakang, **satu
render sekaligus**. Kalau render Production Coded sebelumnya lebih lambat dari 10 kali durasi videonya, render turun ke
720 px; kecepatan yang terukur tampil di halaman Produksi. Scene yang gagal atau kehabisan waktu dicoba sekali lagi; kalau
tetap gagal ia menjadi Title Card bertanda. Hanya satu Production Coded yang berada di langkah Coded Scenes atau Render
pada satu waktu; yang lain mengantre.

Di server 4 core tanpa GPU, render 10 detik video 1080 × 1920 memakan sekitar 1 menit, dan satu video 60 detik (6 Scene)
sekitar 4 menit panggilan Claude ditambah 6–8 menit render.

### 17.8 Batas dan biaya

- **Batas panggilan:** satu Production membuat paling banyak **Scene × 6** panggilan Claude otomatis untuk Coded Scene
  (menulis, memeriksa, memperbaiki). Kalau batas tercapai, Scene yang tersisa menjadi Title Card dengan catatan
  "batas panggilan Claude", supaya satu video buruk tidak menghabiskan kuota langganan.
- **Revisi Anda tidak dihitung** ke batas itu. Jumlah panggilannya tetap ditampilkan per Scene supaya Anda tahu kuota
  yang terpakai.
- **Langganan Claude:** panggilan dicatat **$0** (dengan perkiraan dari CLI sebagai informasi) dan berada di luar Monthly
  Spending Limit. Kalau kuota langganan habis, Production berhenti sebentar dan lanjut sendiri sesudah reset
  ([bagian 10.3](#103-saat-kuota-langganan-habis)).
- **API key Claude:** panggilan ditagih sebesar biaya nyatanya dan ikut ditahan Monthly Spending Limit.
- **Dry Run** Niche Coded memakai template Scene Kit tetap, tanpa Claude, tetapi tetap dirender lewat Chromium: cara gratis
  untuk menguji seluruh jalur.

### 17.9 Yang tidak bisa dilakukan Coded Scenes

- Visual **fotografis atau realistis**: hasilnya motion graphics 3D, bukan foto atau video nyata.
- **Lip-sync**: Character muncul sebagai bentuk sederhana dan tidak mengikuti ucapan.
- Gambar yang dibuat model di dalam Scene, dan Character Reference.
- Mencampur Coded Scenes dengan still atau Motion Clip dalam satu Production.
- Sound Effect pada Niche Coded.
- Menulis atau memperbaiki kode Scene lewat LLM Custom: kode Scene selalu ditulis Claude.
- Mengedit kode Scene dengan tangan: perubahan lewat instruksi revisi ke Claude. Mengetik instruksi revisi di Telegram
  juga belum bisa.

---

## Daftar istilah

| Istilah | Arti |
|---|---|
| **Operator** | Satu-satunya orang yang menjalankan studio, mengatur Niche, dan menjawab Review Gate. |
| **Niche** | Arah konten tetap (topik, bahasa, gaya, suara, default) tempat setiap Idea dan Story dibuat. |
| **Idea** | Konsep video untuk sebuah Niche, dari riset tren atau ditulis sendiri oleh Operator. |
| **Trend Evidence** | Sumber dan alasan yang menunjukkan kenapa sebuah Idea sedang tren. |
| **Novelty** | Seberapa beda sebuah Idea dari video yang sudah dibuat di Niche yang sama. |
| **Idea Backlog** | Idea hasil riset yang belum dipilih (menu Cadangan Ide), masing-masing kedaluwarsa setelah beberapa hari. |
| **Content Rules** | Aturan tetap untuk setiap Story, ditambah daftar hindari milik Niche. |
| **Schedule** | Aturan berulang di Niche yang memulai Production tanpa diminta (tab Jadwal). |
| **Story** | Video dalam bentuk tulisan: hook, alur, dan setiap Line, dibagi ke dalam Scene. |
| **Story Template** | Urutan beat yang diikuti setiap Story di sebuah Niche. |
| **Word Budget** | Jumlah kata maksimal Story agar durasinya pas dengan Format. |
| **Scene** | Satu bagian visual yang utuh, dengan deskripsi visual dan Line yang diucapkan di atasnya. |
| **Line** | Satu ucapan dalam Scene, oleh Narrator atau Character. |
| **Narrator** | Suara pencerita yang tidak terlihat. |
| **Character** | Tokoh bernama yang berbicara, dengan suara dan penampilan sendiri. Tidak di-lip-sync. |
| **Recurring Character** | Character milik Niche yang muncul di banyak Story dengan rupa dan suara yang sama. |
| **Character Reference** | Gambar acuan yang menjaga rupa Character tetap sama di setiap Scene. |
| **Production** | Pembuatan satu Final Video dari satu Idea, termasuk Story, Storyboard, file, biaya, dan kemajuannya. |
| **Working Files** | File antara sebuah Production (suara per Line, still, Motion Clip), disimpan sementara agar bisa dibuka ulang dengan murah. |
| **Dry Run** | Production dengan provider stand-in: tanpa biaya, dengan visual dan suara placeholder. |
| **Storyboard** | Rencana tampilan setiap Scene, berupa satu still per Scene, sebelum Motion Clip dibuat. |
| **Motion Clip** | Visual Scene yang dibuat oleh model video generatif. |
| **Animated Still** | Visual Scene dari satu gambar dengan gerak kamera tambahan. |
| **Video Budget** | Batas biaya satu Production, yang menentukan berapa Scene menjadi Motion Clip. |
| **Monthly Spending Limit** | Batas biaya semua Niche dalam satu bulan. Kalau tercapai, semua produksi berhenti. |
| **Downgrade** | Mengubah Motion Clip yang direncanakan menjadi Animated Still, demi Video Budget atau setelah gagal Quality Check. |
| **Quality Check** | Pemeriksaan otomatis apakah visual Scene sesuai deskripsinya dan bebas cacat. |
| **Background Music** | Musik di bawah Final Video, otomatis dikecilkan saat Line diucapkan. |
| **Sound Effect** | Suara pendek bukan ucapan yang terikat pada momen tertentu dalam Scene. |
| **Captions** | Teks ucapan per kata yang dibakar ke Final Video, mengikuti waktu suara. |
| **Recorded Line** | Line yang diucapkan dengan suara Operator sendiri (**Suara saya**), bukan suara TTS. Operator merekam atau meng-upload take-nya di Recording Gate; take terakhir yang dipakai. |
| **Recording Gate** | Jeda tepat setelah Story disetujui, hanya untuk Production yang punya Recorded Line. Operator merekam setiap Recorded Line sebelum Line lain disuarakan. Autopilot tidak pernah melewatinya. |
| **Take** | Satu rekaman sebuah Recorded Line, direkam di browser atau di-upload dari aplikasi lain. |
| **Format** | Rasio (9:16 atau 16:9) dan durasi target sebuah video. |
| **Final Video** | File video jadi, dengan visual, suara, dan Background Music yang sudah digabung. |
| **Publish Kit** | Judul, deskripsi, hashtag, dan thumbnail yang menyertai Final Video, siap di-upload sendiri oleh Operator. |
| **LLM Custom** | Model bahasa milik Operator sendiri di endpoint yang kompatibel dengan OpenAI (vLLM, Ollama, llama.cpp, LM Studio), disimpan sebagai Provider Account. Bisa mengerjakan Penulisan atau Quality Check; riset tren selalu Claude. |
| **Coded Scene** | Visual Scene yang ditulis Claude sebagai kode animasi 3D dan dirender sendiri oleh studio, tanpa biaya model gambar atau video. Satu Niche memakai Coded Scene untuk semua Scene-nya atau visual hasil generate. |
| **Scene Brief** | Rencana tertulis satu Coded Scene: ide visual, kata di layar, gerak kamera, dan bagian Scene Kit yang dipakai. Menggantikan still di Storyboard. |
| **Scene Kit** | Kumpulan bagian animasi siap pakai milik studio (gerak kamera, teks, material, partikel, masuk dan keluar) yang menjadi bahan Coded Scene. |
| **Coded Look** | Gaya visual Coded Scene sebuah Niche: palet, font, gaya latar, dan energi kamera. |
| **Title Card** | Visual Scene berisi kata kunci Scene di atas latar bergerak, dari Scene Kit tanpa Claude. Ke sinilah Coded Scene di-Downgrade kalau gagal atau Anda memintanya. |
| **Review Gate** | Titik jeda tempat Operator menyetujui, mengedit, atau menolak Idea, Story, atau Storyboard. Recording Gate juga ditampilkan bersama Review Gate, tetapi tidak bisa di-Autopilot. |
| **Autopilot** | Pengaturan per Review Gate, per Niche, yang membuat gate menyetujui sendiri tanpa menunggu Operator. |
| **Provider Account** | Satu set kredensial bernama yang tersimpan untuk satu provider (key, dan region kalau perlu), misalnya akun fal.ai "Kantor" atau token langganan Claude. Satu provider bisa punya beberapa; tepat satu yang aktif dan dipakai semua panggilan, dan hanya Operator yang memindahkannya. |
