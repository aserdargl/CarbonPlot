# API sözleşmesi envanteri

Bu sayfadaki Cargo komutlarını Windows'ta çalıştırmadan önce aynı PowerShell oturumunda test önbelleği yolunu ayarlayın.

```powershell
$env:CARGO_TARGET_DIR = 'C:/test/test_carbonplot/temp_test_x/cargo_equivalence_x'
```

CarbonPlot kökünden envanteri yazmadan doğrulamak için:

```powershell
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_py_contract -- --check
```

`--check` kaldırıldığında araç `docs/API_CONTRACT.md` içindeki imzalardan
`tests_py/api_contract.json` dosyasını üretir.

Sabit Datenburg kaynaklarının SHA-256 özeti ve aktarılan işlev gövdeleri için:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-aa3fa7d'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin check_py_sources -- "$frozen/rust/datenburg_accel/src" 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/carbonplot-38f412f'
```

Datenburg kaynakları ilk aktarımın `aa3fa7d` revizyonundan alınabilir. İsteğe
bağlı CarbonPlot kökü, örneğin `38f412f` aktarım revizyonunun bir kaynak kopyası
olabilir. Argüman verilmezse araç güncel CarbonPlot kaynaklarını karşılaştırır.

# Aşama 3c-1

CarbonPlot kökünden:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-0779099/rust/datenburg_accel/src'
$output = 'C:/test/test_carbonplot/temp_test_x/carbonplot-stage3c1-sources_x'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3c1 -- $frozen $output --write
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3c1 -- $frozen $output --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3c1
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3c1
```

İki Rust ve beş Python kaynak SHA-256'sı sabittir. Extraction `--check`
dosya yazmadan production ve orijinal oracle gövdelerini, yalnız belgelenmiş
sınır dönüşümleri ve rustfmt farklarıyla kontrol eder. `--write` belirtilen
çıktı kökünde kaynak kopyaları üretir.
Standalone orijinal saf Scene3D/GPU kodu 1/2/4/8 worker ile gerçek core
dependency'sinin JSON, RGBA, pick, binary ve hata sonuçlarıyla karşılaştırılır.
Golden ayrı core testindedir; kaynak Python/Qt hostu import edilmez/derlenmez.
Kapsam ve sonuç: `docs/STAGE3C1_VALIDATION.md`.

# Aşama 2 karşılaştırma aracı

Geçici doğrulama aracı, ana workspace dışında kendi Cargo manifest/lock dosyasını
kullanır. Tekrar üretilebilirlik için kaynaklarıyla saklanır. Datenburg'da hiçbir
komut çalıştırmaz ve hiçbir dosya yazmaz.

CarbonPlot kökünde:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-aa3fa7d'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin verify_sources -- $frozen
cargo run --locked --manifest-path tools/equivalence/Cargo.toml
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml
```

`original_*.rs` dosyaları hash'i kayıtlı kaynaklardan alınmış, değiştirilmemiş
saf dilimlerdir. Doğrulama betiği oracle metnini ve üretim hesap gövdelerini
kaynakla karşılaştırır. `main.rs` içindeki ek probe'lar aynı modülde private
Distribution alanlarını yalnız okur; oracle hesaplarını değiştirmez. Üretim
probe'u core'daki gerçek distribution.rs dosyasını `include!` ile derler;
public API ayrıca carbonplot-core bağımlılığı üzerinden çağrılır.

Sabit xorshift64 tohumu iki tarafa aynı girdiyi verir. Raw f64 bit desenleri,
gap NaN'ları, JSON byte'ları ve hata metinleri karşılaştırılır. Rastgele test
tüm girdilerde veya tüm platformlarda eşdeğerlik ispatı değildir.

Ayrıntılı sonuç ve sınırlar: [STAGE2_VALIDATION.md](../../docs/STAGE2_VALIDATION.md).
# Aşama 3a

CarbonPlot kökünde:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-aa3fa7d/rust/datenburg_accel/src'
$output = 'C:/test/test_carbonplot/temp_test_x/carbonplot-stage3a-sources_x'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3a -- $frozen $output --write
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3a -- $frozen $output --check
$inputs = 'C:/test/test_carbonplot/test_assets/carbonplot/stage3a/stage3a_inputs.json'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3a -- --pinned $inputs
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3a -- --pinned $inputs
```

Sabit JSON, NumPy 2.5.4 ile özgün picking testinin `default_rng(413)` tarifinden
üretilen 21 veri kümesini ve 2079 sorguyu içerir. Rust aracı `--pinned` ile
kaynak dosyasının SHA-256 özetini doğrular. Diğer modüller için
xorshift64 tohumu `0x434152424f4e0003`. Oracle kaynak dilimleri, sınır değişiklikleri
ve kapsam: [STAGE3A_VALIDATION.md](../../docs/STAGE3A_VALIDATION.md).
`extract_stage3a` sabit girdi dizininden kaynak özetlerini ve rustfmt sonrası
içeriği doğrular. `--write` ile geçmiş kesitleri ayrı bir çıktı kökünde üretir.
Güncel üretim kodu ilk aktarımın kesitlerinden farklı olabilir.
Varsayılan Cargo binary'si önceki Aşama 2 karşılaştırması olarak korunur.
# Aşama 3b

CarbonPlot kökünden:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-aa3fa7d/rust/datenburg_accel/src'
$output = 'C:/test/test_carbonplot/temp_test_x/carbonplot-stage3b-sources_x'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3b -- $frozen $output --write
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3b -- $frozen $output --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3b
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3b
```

Rust komutu kaynak özetlerini, satır dilimlerini ve sınır dönüşümlerini doğrular.
`--check` karşılaştırır, `--write` belirtilen köke yazar. Üretim için varsayılan
seçim `all`. Ara adımlar `parser`, `analysis`, `grid`, `axes`, `helpers`
ve `main` adlarıyla seçilebilir. Her adımın
ardından `cargo test -p carbonplot-core` çalıştırılır.
Raw probe'lar production kaynak kopyalarının private f64 alanlarını gözler;
public API'ler gerçek core dependency'sinden ayrıca karşılaştırılır.
Sıcaklık hostu test projesinde derlenen orijinal katalog fonksiyonuna delege eder.
Orijinal PyO3 extension/Qt host derlenmez veya çalıştırılmaz.
Kanıt ve sınırlar: `docs/STAGE3B_VALIDATION.md`.

# Aşama 3c-2

CarbonPlot kökünden:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-0779099/rust/datenburg_accel/src'
$output = 'C:/test/test_carbonplot/temp_test_x/carbonplot-stage3c2-sources_x'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3c2 -- $frozen $output --write
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3c2 -- $frozen $output --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3c2
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3c2
```

Extraction ara adımları `groups`, `fits`, `all`; her adımdan sonra core testi.
`--check` kaynak SHA-256 ve rustfmt sonrası tüm dosya gövdelerini salt okunur
denetler. Oracle özgün science hesaplarını ve özgün sıcaklık kataloğunu
CarbonPlot altında derler. Gerçek core API'si, JSON string/f64 bit/fit hata
notları ve serde öncesi raw observer ile karşılaştırılır. Frozen veri yazılmaz.
Kapsam ve sonuç: `docs/STAGE3C2_VALIDATION.md`.

# Stage 3d

Run from the CarbonPlot root:

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-aa3fa7d/rust/datenburg_accel/src'
$output = 'C:/test/test_carbonplot/temp_test_x/carbonplot-stage3d-sources_x'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3d -- $frozen $output --write
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage3d -- $frozen $output --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3d
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3d
```

The extraction checks three pinned Rust sources and six Python expectation
sources without writing to Datenburg. The oracle compiles the pure source
slices under CarbonPlot, compares complete JSON strings and error text, and
checks atomic rejection and snapshot/restore round-trips. Core-dependent
kernels were verified in earlier stages. Python/Qt transport and UI are not
compiled. See docs/STAGE3D_VALIDATION.md for scope and limits.

# Stage 4b

```powershell
$frozen = 'C:/test/test_carbonplot/test_assets/carbonplot/source-provenance/datenburg-0779099/rust/datenburg_accel/src'
$output = 'C:/test/test_carbonplot/temp_test_x/carbonplot-stage4b-sources_x'
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage4b -- $frozen $output --write
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin extract_stage4b -- $frozen $output --check
```

The extractor verifies frozen source hashes and regenerates the codec and its
reference source in the specified output directory.
