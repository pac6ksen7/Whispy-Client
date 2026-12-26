//! Mały program, który pilnuje gry, gdy launcher jest zamknięty. Osobny plik, bo sam launcher
//! wczytuje przy starcie WebKita i sterowniki grafiki, a te zajmują prawie 50 MB.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    whispy_client_lib::watch_game()
}
