#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Some(code) = gpu_bench_studio_lib::native_bench::try_run_cli_mode() {
        std::process::exit(code);
    }
    gpu_bench_studio_lib::run();
}
