// Sem consola extra no Windows em release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    smart_tool_kit_lib::run()
}
