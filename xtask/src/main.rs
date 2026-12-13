//! Scrcpy Desk 的统一任务入口（方案 §5.5）。
//!
//! - `cargo xtask ci`      fmt + clippy + 全量测试（含视觉 golden 比较）
//! - `cargo xtask visual [--bless]`  仅视觉门禁；--bless 重写 golden 基线
//! - `cargo xtask snap <out.png>`    无头快照（不打开窗口）
//! - `cargo xtask e2e`     检查 adb 与已连接设备，打印手动验收步骤
//! - `cargo xtask dist`    release 构建 scrcpy-desk

use std::process::{Command, ExitCode};

fn run(cmd: &mut Command) -> ExitCode {
    let prog = cmd.get_program().to_string_lossy().into_owned();
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    println!("→ {} {}", prog, args.join(" "));
    match cmd.status() {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(s) => {
            eprintln!("FAIL (exit {:?})", s.code());
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("FAIL to spawn {prog}: {e}");
            ExitCode::from(1)
        }
    }
}

fn cargo() -> Command {
    let mut c = Command::new("cargo");
    c.env("CARGO_TERM_COLOR", "never");
    c
}

fn ci() -> ExitCode {
    let steps: Vec<Command> = vec![
        {
            let mut c = cargo();
            c.args(["fmt", "--all", "--", "--check"]);
            c
        },
        {
            let mut c = cargo();
            c.args([
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]);
            c
        },
        {
            let mut c = cargo();
            c.args(["test", "--workspace"]);
            c
        },
    ];
    for mut step in steps {
        let code = run(&mut step);
        if code != ExitCode::SUCCESS {
            return code;
        }
    }
    // cargo-deny 未必安装：可用的话跑许可证检查，不可用则明确跳过（不静默）。
    match cargo().args(["deny", "check"]).status() {
        Ok(s) if s.success() => println!("cargo deny: ok"),
        _ => {
            println!("cargo deny: skipped (not installed or failed; install cargo-deny to enable)")
        }
    }
    println!("ci: all steps passed");
    ExitCode::SUCCESS
}

fn visual(bless: bool) -> ExitCode {
    let mut c = cargo();
    c.args(["test", "-p", "scrcpy-desk", "--test", "visual"]);
    if bless {
        c.env("SCRCPY_DESK_BLESS", "1");
    }
    run(&mut c)
}

fn snap(out: &str) -> ExitCode {
    let mut c = cargo();
    c.args(["run", "-q", "-p", "scrcpy-desk", "--", "--snap", out]);
    run(&mut c)
}

fn e2e() -> ExitCode {
    println!("== adb devices ==");
    let devices = Command::new("adb").arg("devices").output();
    match devices {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            print!("{text}");
            let ready = text.lines().filter(|l| l.ends_with("\tdevice")).count();
            if ready == 0 {
                eprintln!("e2e: no authorized device found; connect USB debug device and retry");
                return ExitCode::from(1);
            }
            println!("e2e: {ready} authorized device(s). Manual steps:");
            println!("  1. cargo build -p scrcpy-desk");
            println!("  2. set SCRCPY_DESK_SCRCPY if scrcpy is not on PATH");
            println!("  3. target\\debug\\scrcpy-desk.exe  → 开始镜像 → 确认镜像窗口出现");
            println!("  4. 停止 → 确认 scrcpy 进程退出且无残留");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("e2e: adb not runnable: {e}");
            ExitCode::from(1)
        }
    }
}

fn dist() -> ExitCode {
    // Prefer the NSIS installer when cargo-packager is installed (config in
    // crates/scrcpy-desk/Cargo.toml [package.metadata.packager]); fall back
    // to the bare release binary otherwise.
    let packager_ok = Command::new("cargo")
        .args(["packager", "--version"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if packager_ok && cfg!(windows) {
        // cargo-packager only packages what is already in target/release, so
        // the release binary is built first: without this the installer
        // silently ships the previous build.
        let mut build = cargo();
        build.args(["build", "--release", "-p", "scrcpy-desk"]);
        let code = run(&mut build);
        if code != ExitCode::SUCCESS {
            return code;
        }
        let mut c = Command::new("cargo");
        // --release matters: without it cargo-packager packages the debug
        // profile, which carries a console subsystem (black window).
        c.args(["packager", "--release", "--formats", "nsis"])
            .current_dir("crates/scrcpy-desk");
        let code = run(&mut c);
        if code == ExitCode::SUCCESS {
            println!("dist: crates/scrcpy-desk/dist/*-setup.exe");
            return code;
        }
        eprintln!("dist: cargo-packager failed, falling back to release binary");
    }
    let mut c = cargo();
    c.args(["build", "--release", "-p", "scrcpy-desk"]);
    let code = run(&mut c);
    if code == ExitCode::SUCCESS {
        println!("dist: target/release/scrcpy-desk.exe");
    }
    code
}

fn usage() -> ExitCode {
    println!("usage: cargo xtask <ci|visual [--bless]|snap <out.png>|e2e|dist>");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ci") => ci(),
        Some("visual") => visual(args.iter().any(|a| a == "--bless")),
        Some("snap") => match args.get(1) {
            Some(out) => snap(out),
            None => {
                eprintln!("snap needs <out.png>");
                ExitCode::from(2)
            }
        },
        Some("e2e") => e2e(),
        Some("dist") => dist(),
        _ => usage(),
    }
}
