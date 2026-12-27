<h1>
  <img src="https://i.ibb.co/8Js6frX/icon-128x128-2x.png" alt="TSUKIYOMI Logo" width="54" height="54" align="absmiddle" />
  &nbsp;TSUKIYOMI
</h1>


โปรแกรมเดสก์ท็อปขนาดเล็กที่เขียนด้วย **Rust** สำหรับค้นหาอนิเมะและดึงไฟล์ซับไตเติลจาก **Bilibili (Global / SEA — `bilibili.tv`)** รองรับทั้ง **Windows** และ **macOS**

![Rust](https://img.shields.io/badge/Rust-2021-E54D2E?style=flat-square&logo=rust&logoColor=white)
![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS-15171C?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3DD68C?style=flat-square)

---

## Preview
![img](https://i.ibb.co/Mkj9wkMy/Screenshot-2026-12-27-104729.png)

---

## ความสามารถหลัก (Features)

- **ค้นหาครบทั้งเว็บและแอพมือถือ:** ยิงทั้ง Bilibili Web API และ Mobile App API (`app.biliintl.com`) พร้อมกัน จึงค้นหาและดึงซับเรื่องที่จำกัดเฉพาะแอพมือถือได้ (เช่น `K-On!`)
- **รองรับวางลิงก์โดยตรง:** พิมพ์ชื่อเรื่อง (อังกฤษ/ไทย) หรือวางลิงก์ `https://www.bilibili.tv/th/play/...` รวมถึงลิงก์ย่อ `b23.tv` ในช่องค้นหาเดียว
- **เลือกรายตอนและภาษาซับจริง:** แสดงรายชื่อตอนทั้งหมดพร้อมภาษาซับที่มีจริงของเรื่องนั้น เลือกโหลดทุกตอนหรือเลือกเฉพาะตอนที่ต้องการได้ พร้อมสถานะโหลดรายตอนแบบ Real-time
- **รองรับ `ASS` และ `SRT`:**
  - คงไฟล์ `.ass` ต้นฉบับของ Bilibili ไว้ครบ (รักษาสไตล์และตำแหน่งเดิม)
  - แปลงไฟล์ซับแบบ `JSON` → `.ass` (ฟอนต์ Tahoma ขอบดำอ่านง่าย) หรือ `.srt` อัตโนมัติ
  - แปลงไฟล์ `.ass` → `.srt` โดยล้างแท็กเอฟเฟกต์และคำสั่งวาดเวกเตอร์ให้สะอาด
- **เลือกบันทึกได้ 2 แบบ:** บีบอัดเป็นไฟล์ **`.zip`** หรือแตกเป็น **โฟลเดอร์แยกตอน** พร้อมตั้งค่า **Default Output Path** ให้บันทึกทันทีโดยไม่ต้องกดเลือกโฟลเดอร์ซ้ำ
- **รองรับบัญชี VIP (`SESSDATA`):** ใส่ Cookie เพื่อดึงตอนที่ติดล็อก VIP หรือต้องล็อกอิน พร้อมแสดงชื่อบัญชี รูปโปรไฟล์ และสถานะ VIP ที่แถบด้านล่าง (ค่าทั้งหมดเก็บไว้ในเครื่องของคุณเท่านั้น)
- **ไฟล์เดี่ยวขนาดเล็ก (~4.5 MB):** ไม่ต้องติดตั้ง Python, Node.js หรือ Runtime เสริม

---

## ดาวน์โหลดและติดตั้ง (Download)

ดาวน์โหลดไฟล์พร้อมใช้งานได้จากหน้า **[Releases](https://github.com/Varomine/tsukiyomi-bili-subtitle-downloader/releases)**

### Windows (x64)
1. ดาวน์โหลด **`TSUKIYOMI-Windows-x64.exe`**
2. ดับเบิลคลิกเปิดใช้งานได้ทันที (ต้องใช้ Windows 10/11 ที่มี Microsoft Edge WebView2 ซึ่งมีติดมากับระบบอยู่แล้ว)
3. หาก Windows SmartScreen แจ้งเตือนในการเปิดครั้งแรก ให้กด **More info → Run anyway**

### macOS (Apple Silicon M1–M4 & Intel Universal)
1. ดาวน์โหลด **`TSUKIYOMI-macOS-universal.dmg`** (หรือ `.zip`)
2. เปิด `.dmg` แล้วลาก **`TSUKIYOMI.app`** เข้าโฟลเดอร์ **Applications**
3. เนื่องจากแอปไม่ได้เซ็นด้วย Apple Developer Certificate ในการเปิดครั้งแรก:
   - คลิกขวาที่ `TSUKIYOMI.app` → เลือก **Open**
   - หรือหาก macOS แจ้งเตือนว่าไม่สามารถตรวจสอบนักพัฒนาได้ ให้เปิด Terminal แล้วรันคำสั่งปลด quarantine ครั้งเดียว:
     ```bash
     xattr -cr /Applications/TSUKIYOMI.app
     ```

---

## คีย์ลัด (Keyboard Shortcuts)

| คีย์ลัด (Windows) | คีย์ลัด (macOS) | การทำงาน |
| --- | --- | --- |
| `Ctrl + K` | `⌘ + K` | โฟกัสช่องค้นหา / วางลิงก์ |
| `↑` / `↓` | `↑` / `↓` | เลื่อนดูรายการผลลัพธ์ฝั่งซ้าย |
| `Enter` | `Return` | ค้นหาหรือโหลดรายละเอียดเรื่อง |
| `Esc` | `Esc` | ปิดหน้าต่างตั้งค่า |

---

## การตั้งค่า `SESSDATA` Cookie (ไม่บังคับ)

อนิเมะทั่วไปสามารถดึงซับได้ทันทีโดยไม่ต้องล็อกอิน แต่หากต้องการดึงตอนที่ต้องล็อกอินหรือติด VIP:

1. ล็อกอินที่ https://www.bilibili.tv บนเบราว์เซอร์
2. กด `F12` → แท็บ **Application** (หรือ **Storage** บน Firefox) → **Cookies** → `https://www.bilibili.tv`
3. คัดลอกค่า **Value** ของคุกกี้ชื่อ **`SESSDATA`**
4. เปิดแอป **TSUKIYOMI** → กดปุ่มเฟืองมุมขวาบน → วางลงช่อง **BILIBILI SESSDATA COOKIE** แล้วกด **บันทึก**

> ค่าการตั้งค่าจะถูกบันทึกไว้เฉพาะในเครื่องของคุณ:
> - **Windows:** `%APPDATA%\Tsukiyomi\config.json`
> - **macOS:** `~/Library/Application Support/Tsukiyomi/config.json`

---

## การ Build จากซอร์สโค้ด (Build from Source)

ต้องมี [Rust (stable)](https://rustup.rs/) ติดตั้งอยู่บนเครื่อง

### Windows
```powershell
cargo build --release
# ไฟล์ที่ได้: target\release\tsukiyomi.exe
```

### macOS
```bash
# Build เฉพาะชิปของเครื่องปัจจุบัน
./scripts/package-macos.sh

# หรือ Build แบบ Universal (Apple Silicon + Intel) พร้อมสร้าง .dmg และ .zip
./scripts/package-macos.sh --universal
# ไฟล์ที่ได้: dist/TSUKIYOMI-macOS-universal.dmg และ .zip
```

### สร้าง Release อัตโนมัติผ่าน GitHub Actions
โปรเจกต์มี Workflow พร้อมใช้งานอยู่ที่ [`.github/workflows/release.yml`](.github/workflows/release.yml):
- **สร้างไฟล์ทดสอบโดยไม่ออก Release:** ไปที่แท็บ **Actions → Build & Release → Run workflow** แล้วดาวน์โหลดไฟล์ทั้ง Windows และ macOS จากส่วน Artifacts
- **สร้าง Release พร้อมแนบไฟล์อัตโนมัติ:** Push แท็กเวอร์ชันขึ้น GitHub:
  ```bash
  git tag v1.0.0
  git push origin v1.0.0
  ```

---

## โครงสร้างโปรเจกต์

```text
.
├── .github/workflows/release.yml  # GitHub Actions build Windows + macOS Universal
├── scripts/
│   ├── gen_macos_icon.py          # สร้าง AppIcon.iconset สำหรับ macOS
│   └── package-macos.sh           # แพ็ก TSUKIYOMI.app, .dmg และ .zip
├── src/
│   ├── main.rs                    # หน้าต่าง Native (tao + wry), IPC และ File Dialog
│   ├── bilibili.rs                # Bilibili SEA Web + Mobile App API Client
│   ├── converter.rs               # แปลงซับ JSON/ASS/SRT และสร้าง ZIP / Folder
│   └── config.rs                  # บันทึก Default Output Path และ SESSDATA
├── ui/
│   ├── index.html
│   ├── style.css
│   └── app.js
├── build.rs                       # ฝังไอคอน .ico ลงในไฟล์ .exe บน Windows
└── Cargo.toml
```

---

## License

เผยแพร่ภายใต้สัญญาอนุญาต [MIT License](LICENSE) — สร้างขึ้นเพื่อการศึกษาและการใช้งานส่วนตัว
