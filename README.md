# Lumen Brawl

Brawler arena neon untuk Android, ditulis dengan Rust. Kumpulkan cahaya, isi daya dash, lalu lempar lawan keluar dari ring yang terus menyusut. Main sendiri melawan 3 bot, atau 2-4 pemain lewat satu hotspot tanpa internet.

[![Build Android APK](https://github.com/clouvydisini-cmd/lumen-brawl/actions/workflows/android.yml/badge.svg)](https://github.com/clouvydisini-cmd/lumen-brawl/actions/workflows/android.yml)
[**Unduh APK terbaru**](https://github.com/clouvydisini-cmd/lumen-brawl/releases/latest/download/LumenBrawl.apk)

## Cara main

- Kumpulkan kristal cahaya di arena. Setiap kristal menambah energi dash.
- Saat energi penuh, dash menabrak lawan dan melemparnya menjauh. Lawan yang keluar ring akan gugur.
- Ring menyusut setelah beberapa detik. Semakin lama, area bermain semakin sempit.
- Ronde dimenangkan oleh pemain terakhir yang bertahan. Pertama yang mencapai 3 poin memenangkan pertandingan.

| Mode | Isi |
| --- | --- |
| `MAIN SOLO (3 BOT)` | Kamu melawan 3 bot di satu HP. |
| `HOST HOTSPOT` | HP kamu menjadi tuan rumah untuk 2-4 pemain lewat hotspot. |
| `JOIN HOTSPOT` | Bergabung ke host di hotspot yang sama. Host dicari otomatis, atau ketik IP manual. |

## Kontrol

**Android**

- Joystick kiri: gerakkan pemain. Joystick muncul di mana pun kamu menyentuh sisi kiri layar.
- Tombol `DASH` di kanan: dash saat energi penuh.
- Tombol `< KELUAR`: kembali ke menu atau keluar dari pertandingan.

**Desktop (untuk uji coba)**

- `WASD` atau panah: gerakkan pemain.
- `Space`: dash.
- `Esc` atau `Backspace`: kembali.
- Mouse juga bisa dipakai: tahan dan geser di sisi kiri sebagai joystick, klik tombol `DASH` di kanan.

## Main lewat hotspot

1. Di HP tuan rumah, aktifkan hotspot portabel. Lalu buka **HOST HOTSPOT**. IP hotspot tampil di panel, contoh `192.168.43.1`.
2. Di HP pemain lain, sambungkan Wi-Fi ke hotspot yang sama, lalu buka **JOIN HOTSPOT**.
3. Tunggu nama host muncul di daftar **HOST TERDEKAT**, lalu tekan barisnya. Jika daftar kosong, ketik IP host secara manual dengan keypad lalu tekan **HUBUNGKAN**.
4. Setelah minimal 2 pemain bergabung, tuan rumah menekan **MULAI PERTANDINGAN**. Maksimal 4 pemain.

Tidak perlu internet, akun, atau server. Host berjalan otoritatif pada 60 Hz dan mengirim snapshot 30 Hz ke klien, jadi semua HP melihat pertandingan yang sama. Jika hotspot memblokir broadcast UDP, pakai input IP manual.

## Build

### Otomatis lewat GitHub Actions

Workflow [`.github/workflows/android.yml`](.github/workflows/android.yml) berjalan setiap push ke `main` atau lewat `workflow_dispatch`. Workflow ini:

1. Menyiapkan aset lewat `scripts/prepare-assets.py` (unduh font Rajdhani, buat ikon launcher).
2. Menjalankan 24 unit test (`cargo test --lib`).
3. Membangun APK release dengan `cargo-quad-apk`.
4. Memeriksa tanda tangan, `zipalign` 16 KiB, nama paket, label, activity, dan kedua ABI (`arm64-v8a`, `x86_64`).
5. Mengunggah APK sebagai artifact `LumenBrawl-APK`.
6. Memperbarui rilis `apk-latest` agar APK bisa diunduh langsung dari HP.

APK memakai debug keystore dari `cargo-quad-apk`. Untuk rilis Play Store, siapkan keystore sendiri.

### Lokal (desktop)

Font dan ikon launcher bersifat biner, jadi tidak disimpan di repo. Siapkan sekali dengan:

```sh
python3 scripts/prepare-assets.py   # butuh Pillow untuk membuat ikon
cargo run                           # main di desktop untuk uji cepat
cargo test --lib                    # 24 tes simulasi, protokol, dan jaringan UDP
```

### Lokal (Android)

Kebutuhan:

- Rust 1.95.0 (dipilih otomatis oleh `rust-toolchain.toml`) dengan target `aarch64-linux-android` dan `x86_64-linux-android`.
- Android SDK 35 dengan build-tools 35.0.0, NDK `28.2.13676358`, dan JDK 17.
- `cargo-quad-apk` dari fork yang cocok dengan Rust 1.95:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo +1.95.0 install --git https://github.com/hoklims/cargo-quad-apk \
  --rev bdb61325ce1aecf09ed8969690f53c86c846c118 --locked cargo-quad-apk

export ANDROID_HOME=/path/ke/android-sdk
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
cargo quad-apk build --release
# hasil: target/android-artifacts/release/apk/*.apk
```

## Struktur proyek

| Berkas | Isi |
| --- | --- |
| `src/game.rs` | Simulasi arena, dash, tabrakan, badai, bot, ronde, dan pertandingan. |
| `src/protocol.rs` | Paket teks `L1|...` untuk snapshot dan input, dengan validasi. |
| `src/net.rs` | Host dan klien UDP: penemuan host, join, input, snapshot, timeout. |
| `src/art.rs` | Render arena, pemain, kristal, efek, font, dan komponen UI. |
| `src/input.rs` | Joystick sentuh, tombol dash, dan kontrol keyboard/mouse. |
| `src/screens_*.rs` | Layar menu, lobby hotspot, join, HUD, dan hasil pertandingan. |
| `src/app.rs` | State machine dan loop utama permainan. |
| `scripts/prepare-assets.py` | Mengunduh font Rajdhani (OFL 1.1) dan membuat ikon launcher secara prosedural. |
| `assets/fonts/` | Font Rajdhani Bold dan SemiBold (dibuat oleh `prepare-assets.py`). |
| `android_res/` | Ikon launcher untuk semua kepadatan layar (dibuat oleh `prepare-assets.py`). |

## Teknologi

- [macroquad](https://github.com/not-fl3/macroquad) 0.4.16 untuk render dan input.
- `socket2` dan `if-addrs` untuk jaringan UDP lokal.
- UDP port `47800` untuk permainan dan `47801` untuk penemuan host.
- Format paket teks sederhana `L1|...` dengan batas nilai, sehingga paket rusak atau asing ditolak.
