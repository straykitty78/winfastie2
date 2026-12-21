# ⚡ winfastie

<p align="center">
  <b>Tired of opening endless browser tabs and wasting hours setting up a PC? This app is for you!</b>
</p>

---

## 🖤 Overview

`winfastie` is a high-performance, lightweight Windows deployment utility featuring a minimalist **Noir aesthetic**. Powered by `winget`, it allows you to batch-install all your essential software with a single click, completely eliminating setup fatigue.

## ✨ Key Features

* **Custom Noir Interface:** Sleek dark-mode native desktop interface built with Rust and `egui`/`eframe`.
* **Winget Integration:** Asynchronous background execution of Windows Package Manager commands with real-time progress tracking and live stream output logging.
* **Optional Debloat Tool:** Launches Win11Debloat only after the user opts in. It downloads and runs a PowerShell script from [debloat.raphi.re](https://debloat.raphi.re/); review the script before launching.
* **Modular Configuration:** Easily customize categories and software packages via an external `config/settings.json` file.
* **Standalone Ready:** Build an optimized Windows executable with Cargo.

## 🚀 Getting Started

### Option A: Run from Source (Recommended)
1. Clone the repository:
   ```bash
   git clone [https://github.com/micky1028/winfastie.git](https://github.com/micky1028/winfastie.git)
   cd winfastie
   ```
2. Build the Windows executable (requires Rust and Visual Studio C++ Build Tools):
   ```bash
   cargo build --release
   ```
   The executable is created at `target/release/winfastie.exe`.
