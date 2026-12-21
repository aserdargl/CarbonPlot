# CarbonPlot bakım araçları

## Birim kataloğunu eşitleme

CarbonPlot deposunun kökünden, Datenburg kaynak ağacını göstererek çalıştır:

```powershell
cargo run --locked -p carbonplot-core --bin carbonplot-sync-unit-catalog -- D:/MySoftware/Datenburg --check
```

Katalog `crates/carbonplot-core/src/unit_catalog.rs` altında tutulur. Python bağdaştırıcısı `unit-catalog` özelliğini etkinleştirir.

Gömülü kataloğu yeniden üretmek için `--check` seçeneğini kaldır.

## Windows ABI3 paketi

CarbonPlot deposunun kökünden Windows x64 CPython yolunu ve geçici çıktı dizinini ver:

```powershell
$env:CARGO_TARGET_DIR = 'C:/test/test_carbonplot/temp_test_x/cargo_wheel_target_x'
cargo run --locked --release --manifest-path tools/wheel_package/Cargo.toml -- --output C:/test/test_carbonplot/temp_test_x/wheel_output_x --python D:/MySoftware/Datenburg/.venv/Scripts/python.exe
```

Komut wheel dosyasını, SHA-256 manifestini ve `presentation.rs` dosyasını belirtilen dizine yazar. Paket kurulumunu başlatmaz.

Windows Rust test derlemeleri için ayrı çıktı dizini kullan:

```powershell
$env:CARGO_TARGET_DIR = 'C:/test/test_carbonplot/temp_test_x/cargo_tests_x'
cargo test --workspace --locked
```
