//! A stand-in `claude.cmd` for the Skill Finder tests. It records every call
//! to `calls.txt` and answers from `<key>.out` / `<key>.code` files, so the
//! real CLI is never run.
#![cfg(windows)]

use std::fs;
use std::path::PathBuf;

use v2_lib::skill_finder::claude_plugins::ClaudeCli;

const SCRIPT: &str = r#"@echo off
>>"%~dp0calls.txt" echo(%*
set "KEY=%~1"
if not "%~2"=="" set "KEY=%~2"
if "%~2"=="marketplace" set "KEY=marketplace-%~3"
if exist "%~dp0%KEY%-%~3.out" set "KEY=%KEY%-%~3"
if exist "%~dp0%KEY%.hang" ping -n 6 127.0.0.1 >nul
if exist "%~dp0%KEY%.out" type "%~dp0%KEY%.out"
set CODE=0
if exist "%~dp0%KEY%.code" set /p CODE=<"%~dp0%KEY%.code"
exit /b %CODE%
"#;

pub struct FakeClaude {
    dir: tempfile::TempDir,
}

impl FakeClaude {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("claude.cmd"), SCRIPT.replace('\n', "\r\n")).unwrap();
        Self { dir }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.path().join("claude.cmd")
    }

    /// What the call named by `key` prints and exits with.
    pub fn answer(&self, key: &str, stdout: &str, code: i32) {
        fs::write(self.dir.path().join(format!("{key}.out")), stdout.replace('\n', "\r\n")).unwrap();
        fs::write(self.dir.path().join(format!("{key}.code")), format!("{code}\r\n")).unwrap();
    }

    /// The call named by `key` sits for about five seconds before answering.
    pub fn hang(&self, key: &str) {
        fs::write(self.dir.path().join(format!("{key}.hang")), "").unwrap();
    }

    /// Every argument list the fake was run with, one per call.
    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.path().join("calls.txt"))
            .map(|t| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
            .unwrap_or_default()
    }

    pub fn cli(&self) -> ClaudeCli {
        ClaudeCli::at(self.path())
    }
}
