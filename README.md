# Thu Âm Ứng Dụng — App Recorder

[![Build Windows Release](https://github.com/bao1scada/app-recorder/actions/workflows/build.yml/badge.svg)](https://github.com/bao1scada/app-recorder/actions/workflows/build.yml)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?logo=windows)
![Rust](https://img.shields.io/badge/rust-stable-orange?logo=rust)
![Binary Size](https://img.shields.io/badge/size-~3.7%20MB-22C55E)

Ứng dụng **thu âm riêng từng ứng dụng** (hoặc toàn bộ âm thanh hệ thống) trên Windows, viết bằng **Rust** (`egui`/`eframe` + **Windows WASAPI** + **Media Foundation**).

Đóng gói thành **1 file `.exe` duy nhất (~3.66 MB)** — mở lên là dùng ngay, **không cần cài FFmpeg**, không cần DLL ngoài, không cần driver âm thanh ảo (VB-Cable).

---

## Mục lục

- [Tính năng nổi bật](#tính-năng-nổi-bật)
- [Yêu cầu hệ thống](#yêu-cầu-hệ-thống)
- [Cách tải & Chạy ngay](#cách-tải--chạy-ngay)
- [Hướng dẫn sử dụng (A–Z)](#hướng-dẫn-sử-dụng-a-z)
- [Quy ước đặt tên file & Lưu cấu hình](#quy-ước-đặt-tên-file--lưu-cấu-hình)
- [Kiến trúc kỹ thuật & Cấu trúc mã nguồn](#kiến-trúc-kỹ-thuật--cấu-trúc-mã-nguồn)
- [Tự build từ mã nguồn](#tự-build-từ-mã-nguồn)
- [Xử lý sự cố thường gặp (FAQ)](#xử-lý-sự-cố-thường-gặp-faq)

---

## Tính năng nổi bật

- **Thu riêng 1 ứng dụng (Per-App Audio Capture):** Sử dụng **WASAPI Process Loopback** (`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`), tự động bắt trọn âm thanh của cả ứng dụng chính lẫn các tiến trình con (rất quan trọng cho Chrome, Edge, Discord, Electron, game launcher...). Không lẫn tiếng thông báo Windows hay ứng dụng khác.
- **Thu toàn bộ hệ thống:** Tùy chọn `Toàn bộ âm thanh hệ thống` ngay đầu danh sách nguồn âm thanh.
- **Trộn thêm Micro (tùy chọn):** Hỗ trợ thu song song và trộn trực tiếp âm thanh từ Micro mặc định vào file ghi âm.
- **Danh sách app thông minh:** Liệt kê tất cả ứng dụng đang mở cửa sổ **và** các tiến trình âm thanh chạy nền, tự động ưu tiên đưa lên đầu và gắn nhãn xanh `● ... [Đang phát]` cho app đang có phiên âm thanh hoạt động. Hỗ trợ ô **tìm nhanh** và nút **Làm mới**.
- **2 định dạng xuất chất lượng cao (không cần FFmpeg):**
  - **MP3 (192 kbps, 48 kHz Stereo):** Mã hóa trực tiếp bằng **Windows Media Foundation** (`IMFSinkWriter` + `MFAudioFormat_MP3`) tích hợp sẵn trong Windows 10/11.
  - **WAV (16-bit PCM, 48 kHz Stereo):** Ghi không nén bằng `hound`, phù hợp hậu kỳ âm thanh.
- **Giao diện Dark Mode Tiếng Việt gọn nhẹ (~430×540):**
  - Thanh đo mức âm lượng stereo **L/R (VU meter)** realtime với hiệu ứng hạ mượt.
  - Đồng hồ đếm thời gian (`HH:MM:SS`) và dung lượng file cập nhật liên tục.
  - Nút **Tạm dừng / Tiếp tục** ngay trong lúc thu.
  - Tự đặt tên file theo tên ứng dụng + ngày giờ, nút **Chọn thư mục...**, **Mở thư mục**, và nút **Hiện file** ngay sau khi lưu xong.
  - Tự động lưu nhớ thư mục lưu, định dạng, và trạng thái trộn Micro.

---

## Yêu cầu hệ thống

| Thành phần | Yêu cầu |
| :--- | :--- |
| **Hệ điều hành** | **Windows 10 Build 20348+ (21H2 trở lên)** hoặc **Windows 11** (64-bit) — bắt buộc để Windows hỗ trợ API `WASAPI Process Loopback` (thu riêng từng app). |
| **Phần mềm đi kèm** | **Không cần.** Không cần FFmpeg, không cần VB-Cable, không cần cài runtime phụ. |
| **Micro** *(tùy chọn)* | Cần có thiết bị thu âm mặc định nếu bật `Trộn thêm âm thanh Micro mặc định`. |
| **Media Foundation** | Có sẵn trên các bản Windows 10/11 tiêu chuẩn. *(Bản Windows N/KN cần cài thêm Media Feature Pack để xuất MP3; WAV luôn hoạt động.)* |

---

## Cách tải & Chạy ngay

### Cách 1: Tải file `.exe` build sẵn từ GitHub Actions (Nhanh nhất)

1. Mở tab [**Actions**](https://github.com/bao1scada/app-recorder/actions/workflows/build.yml) của repository này.
2. Bấm vào lần chạy mới nhất có dấu tích xanh (`✓ Build Windows Release`).
3. Cuộn xuống mục **Artifacts** và bấm tải **`app-recorder-windows-x64`**.
4. Giải nén file `.zip` để lấy `app-recorder.exe` và mở trực tiếp để sử dụng.

> **Lưu ý về Windows SmartScreen:** Vì file `.exe` được build tự động và chưa có chứng chỉ ký số (Code Signing), lần đầu mở Windows có thể hiện cảnh báo *"Windows protected your PC"*. Bạn chỉ cần bấm **More info** → **Run anyway** để chạy.

### Cách 2: Tự build từ mã nguồn

Xem hướng dẫn chi tiết ở mục [Tự build từ mã nguồn](#tự-build-từ-mã-nguồn).

---

## Hướng dẫn sử dụng (A–Z)

1. **Mở ứng dụng `app-recorder.exe`**
   - Cửa sổ chính hiện trạng thái **`Sẵn sàng`** (màu xanh lá) ở góc trên bên phải.
2. **Chọn nguồn âm thanh**
   - Trong khung **Nguồn âm thanh**, bạn có thể gõ từ khóa vào ô *"Tìm nhanh tên ứng dụng..."* để lọc danh sách.
   - Bấm **`↻ Làm mới`** nếu bạn vừa mở thêm ứng dụng mới.
   - Mở menu thả xuống và chọn:
     - **`🖥 Toàn bộ âm thanh hệ thống`** để thu tất cả tiếng phát ra loa/tai nghe mặc định.
     - Hoặc chọn một ứng dụng cụ thể (có thể chọn ngay cả khi app **chưa** phát tiếng; các app đang phát tiếng sẽ có dấu chấm xanh và nhãn **`[Đang phát]`** ở đầu danh sách).
3. **Bật/tắt Micro (tùy chọn)**
   - Đánh dấu **`Trộn thêm âm thanh Micro mặc định`** nếu muốn ghi kèm giọng nói của bạn vào cùng file thu.
4. **Chọn định dạng & thư mục lưu**
   - Chọn **`MP3 (192 kbps)`** (file nhẹ, dễ chia sẻ) hoặc **`WAV (Không nén)`** (chất lượng gốc, dung lượng lớn hơn ~10 MB/phút).
   - Bấm **`Chọn thư mục...`** để đổi nơi lưu file, hoặc **`Mở thư mục`** để mở nhanh bằng File Explorer.
5. **Bắt đầu thu âm**
   - Bấm **`● Bắt đầu thu`**.
   - Thanh trạng thái chuyển sang **`● Đang thu`** (màu đỏ).
   - Theo dõi tín hiệu âm thanh qua 2 thanh **VU meter L / R**, thời gian đã thu (`00:00:00`) và **Dung lượng file** realtime.
   - *(Lưu ý: Khi đang thu, các tùy chọn nguồn âm thanh, Micro, định dạng và thư mục lưu sẽ tạm khóa để đảm bảo tính toàn vẹn file.)*
6. **Tạm dừng / Tiếp tục (nếu cần)**
   - Bấm **`⏸ Tạm dừng`** để ngừng ghi tạm thời (dữ liệu âm thanh trong lúc tạm dừng sẽ được bỏ qua, đồng hồ và file không tăng thêm).
   - Bấm **`▶ Tiếp tục`** để thu nối tiếp vào cùng file đó.
7. **Dừng & Lưu**
   - Bấm **`■ Dừng & Lưu`**.
   - Phần mềm sẽ đóng và hoàn tất header file WAV/MP3 an toàn, sau đó hiện thông báo xanh **"Đã lưu thành công"** kèm tên file.
   - Bấm **`Hiện file`** để mở File Explorer và trỏ thẳng tới file vừa thu.

---

## Quy ước đặt tên file & Lưu cấu hình

### Tên file tự động

Mọi file thu âm đều được tự động đặt tên theo mẫu:

```text
<TênNguồn>_YYYY-MM-DD_HH-MM-SS.<mp3|wav>
```

- Với **ứng dụng**: tự bỏ đuôi `.exe` và lọc bỏ các ký tự cấm trên Windows (`\ / : * ? " < > |`), giới hạn độ dài tối đa 60 ký tự.
  - Ví dụ: `chrome_2026-12-27_20-35-10.mp3`, `Discord_2026-12-27_21-00-02.wav`
- Với **Toàn bộ hệ thống**:
  - Ví dụ: `ToanBoHeThong_2026-12-27_20-40-00.mp3`

### Thư mục lưu mặc định

```text
%USERPROFILE%\Music\AppRecorder
```

*(Thư mục sẽ được tự động tạo khi bạn bấm Bắt đầu thu hoặc Mở thư mục.)*

### File cấu hình

Ứng dụng tự lưu các tùy chọn gần nhất tại:

```text
%APPDATA%\AppRecorder\config.json
```

Ví dụ nội dung:

```json
{
  "output_dir": "C:\\Users\\TenCuaBan\\Music\\AppRecorder",
  "format": "Mp3",
  "include_mic": false
}
```

---

## Kiến trúc kỹ thuật & Cấu trúc mã nguồn

```text
app-recorder/
├── .github/
│   └── workflows/
│       └── build.yml      # GitHub Actions CI: test & build Windows release (.exe)
├── Cargo.toml             # Dependencies & release optimization profile
├── Cargo.lock
└── src/
    ├── main.rs            # Entry point (ẩn console ở bản release), cấu hình cửa sổ
    ├── ui.rs              # Giao diện Dark Mode Tiếng Việt (egui/eframe), VU meter, Font Segoe UI
    ├── apps.rs            # Quét cửa sổ đang mở + truy vấn phiên âm thanh WASAPI đang hoạt động
    ├── audio.rs           # Engine thu âm WASAPI (Process/System/Mic) & ghi WAV/MP3
    └── config.rs          # Đọc/ghi config.json, chuẩn hóa tên file & unit tests
```

### Luồng xử lý âm thanh

1. **Khám phá ứng dụng (`src/apps.rs`):**
   - Dùng `IAudioSessionManager2` / `IAudioSessionControl2` trên thiết bị phát mặc định (`eRender` / `eConsole`) để lấy danh sách PID và tên `.exe` đang ở trạng thái `AudioSessionStateActive`.
   - Dùng `EnumWindows` + `QueryFullProcessImageNameW` để liệt kê các cửa sổ đang hiển thị (bỏ qua cửa sổ hệ thống ẩn như `Program Manager`, `Default IME`, `ApplicationFrameHost.exe`, và bỏ qua chính nó).
   - Gộp theo tên `.exe` (không phân biệt hoa thường), đánh dấu `is_playing_audio = true` nếu bất kỳ tiến trình nào cùng tên `.exe` đang phát tiếng (hữu ích cho app đa tiến trình). Bổ sung thêm các tiến trình âm thanh chạy nền không có cửa sổ (trừ `audiodg.exe`).
2. **Thu âm WASAPI (`src/audio.rs`):**
   - Định dạng nội bộ thống nhất trên mọi nguồn thu: **48.000 Hz, 2 kênh (Stereo), 32-bit IEEE float** nhờ cờ `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY`.
   - **Process Loopback (theo app):** Gọi `ActivateAudioInterfaceAsync` với `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` và `AUDIOCLIENT_ACTIVATION_PARAMS` (`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`). Sử dụng struct `#[repr(C)] BlobPropVariant` không implement `Drop` để tránh `PropVariantClear` gọi `CoTaskMemFree` lên bộ nhớ stack, và **không** gọi `GetMixFormat()` trên client loopback tiến trình (trả về `E_NOTIMPL`).
   - **System Loopback:** Kích hoạt `IAudioClient` từ thiết bị phát mặc định với `AUDCLNT_STREAMFLAGS_LOOPBACK`.
   - **Trộn Micro (tùy chọn):** Chạy trên 1 thread riêng thu từ `eCapture` / `eConsole` vào hàng đợi vòng giới hạn 1 giây để tránh rò rỉ bộ nhớ, trộn trực tiếp với soft clamp `[-1.0, 1.0]`. Khi app mục tiêu im lặng nhưng bật Micro, luồng vẫn xuất dữ liệu Micro để không bị mất tiếng.
   - **Tạm dừng & Im lặng:** Khi `AUDCLNT_BUFFERFLAGS_SILENT` được bật, dữ liệu được điền `0.0` thay vì đọc vùng nhớ chưa khởi tạo. Khi Pause, buffer vẫn được xả (drain) liên tục nhưng không ghi ra file.
3. **Xuất file (`AudioWriter`):**
   - **WAV:** Chuyển `f32` sang `i16` và ghi qua `hound::WavWriter`.
   - **MP3:** Chuyển `f32` sang `i16` little-endian và đưa vào Windows Media Foundation `IMFSinkWriter` (`MFAudioFormat_PCM` → `MFAudioFormat_MP3` ở **192 kbps / 24.000 byte/s**). Dùng `Drop` guard đảm bảo giải phóng `IMFSinkWriter` trước khi gọi `MFShutdown()` và `CoUninitialize()`.
4. **Giao diện (`src/ui.rs`):**
   - Dùng `eframe` (`glow` backend, `default_fonts`).
   - Tự động nạp font hệ thống Windows (`C:\Windows\Fonts\segoeui.ttf`, fallback `arial.ttf` / `tahoma.ttf`) để hiển thị sắc nét toàn bộ dấu tiếng Việt mà không phải nhúng file font nặng vào binary.
   - Khi đang thu sẽ yêu cầu vẽ lại khoảng ~30 FPS để VU meter mượt; khi nghỉ sẽ không tốn CPU.

### Cấu hình tối ưu dung lượng Release

Trong `Cargo.toml`:

```toml
[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
strip = true
```

---

## Tự build từ mã nguồn

### Yêu cầu môi trường

- **Rust stable** (khuyên dùng target `x86_64-pc-windows-msvc`).
- **Visual Studio Build Tools** (với workload *Desktop development with C++* và Windows SDK).
  - *(Nếu dùng `x86_64-pc-windows-gnu`, cần cài đầy đủ MinGW-w64 có `gcc.exe`, `as.exe` và `dlltool.exe` trên `PATH`.)*

### Các bước thực hiện

```powershell
# 1. Clone repo
git clone https://github.com/bao1scada/app-recorder.git
cd app-recorder

# 2. Chạy unit test (kiểm tra tên file, UTF-8, xuất file WAV & MP3)
cargo test

# 3. Build bản release tối ưu dung lượng
cargo build --release
```

File thực thi sau khi build nằm tại:

```text
target\release\app-recorder.exe
```

### CI/CD trên GitHub Actions

Mỗi lần `push` lên nhánh `main` (hoặc chạy thủ công qua `workflow_dispatch`), workflow [`.github/workflows/build.yml`](.github/workflows/build.yml) sẽ tự động:
1. Cài Rust stable trên `windows-latest` (MSVC).
2. Cache Cargo dependencies (`Swatinem/rust-cache@v2`).
3. Chạy `cargo test --verbose`.
4. Chạy `cargo build --release`.
5. Upload file `target/release/app-recorder.exe` thành artifact tên `app-recorder-windows-x64`.

---

## Xử lý sự cố thường gặp (FAQ)

### 1. Không thấy ứng dụng cần thu trong danh sách
- Bấm nút **`↻ Làm mới`** sau khi đã mở ứng dụng.
- Xóa từ khóa lọc trong ô *"Tìm nhanh tên ứng dụng..."*.
- Một số ứng dụng nền không có cửa sổ sẽ chỉ xuất hiện sau khi chúng **bắt đầu phát âm thanh**.

### 2. Chọn đúng app nhưng VU meter không nhảy / file im lặng
- Đảm bảo ứng dụng đang phát âm thanh ra **thiết bị phát mặc định** của Windows (*Settings → System → Sound → Volume mixer*).
- Kiểm tra xem bạn đang chạy đúng phiên bản **Windows 10 Build 20348+ (21H2+)** hoặc **Windows 11**. Các bản Windows 10 cũ hơn không hỗ trợ API `Process Loopback` (trong trường hợp đó bạn vẫn có thể chọn `Toàn bộ âm thanh hệ thống`).
- Nếu ứng dụng đang phát bằng chế độ Exclusive Mode hoặc DRM đặc biệt, Windows có thể chặn loopback.

### 3. Bật Micro nhưng báo lỗi không mở được Micro
- Kiểm tra máy có cắm Micro và đã đặt thiết bị thu âm mặc định trong Windows chưa.
- Vào **Windows Settings → Privacy & security → Microphone**, đảm bảo đã bật quyền truy cập Micro cho ứng dụng desktop (**Let desktop apps access your microphone**).

### 4. Báo lỗi khi tạo file MP3
- Nếu dùng Windows bản **N / KN** (không kèm sẵn codec đa phương tiện), hãy cài **Media Feature Pack** từ *Optional Features* của Windows — hoặc chuyển sang chọn định dạng **WAV (Không nén)**.

### 5. Làm sao để biết mình đang dùng đúng thiết bị thu/phát nào?
- Ứng dụng hiện tự động lấy thiết bị **Output mặc định (`eRender` / `eConsole`)** và **Input Micro mặc định (`eCapture` / `eConsole`)** của Windows. Bạn chỉ cần đổi thiết bị mặc định trong thanh âm lượng Windows (góc dưới phải màn hình) rồi bấm bắt đầu thu lại.
