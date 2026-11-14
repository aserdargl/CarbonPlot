# Aşama 3c-1

CarbonPlot kökünden:

```powershell
python tools/equivalence/extract_stage3c1.py --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3c1
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3c1
```

İki Rust ve beş Python kaynak SHA-256'sı sabittir. Extraction `--check`
dosya yazmadan production ve orijinal oracle gövdelerini, yalnız belgelenmiş
sınır dönüşümleri ve rustfmt farklarıyla kontrol eder. `--check` olmadan
yalnız CarbonPlot'taki bu kaynak kopyalarını üretir; frozen fixture'a yazmaz.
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
python tools/equivalence/verify_sources.py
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
python tools/equivalence/extract_stage3a.py --check
python tools/equivalence/generate_stage3a_inputs.py
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3a -- target/stage3a_inputs.json
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3a -- target/stage3a_inputs.json
```

NumPy 2.5.4 ile özgün picking testinin default_rng(413) tarifini kullanır.
Geçici girdiler `target/` altındadır; frozen fixture yazılmaz. Diğer modüller için
xorshift64 tohumu `0x434152424f4e0003`. Oracle kaynak dilimleri, sınır değişiklikleri
ve kapsam: [STAGE3A_VALIDATION.md](../../docs/STAGE3A_VALIDATION.md).
`extract_stage3a.py` argümansız yalnız CarbonPlot içindeki kopyaları yeniden yazar;
`--check` kaynak hash'lerini ve rustfmt sonrası beklenen içeriği salt okunur doğrular.
Varsayılan Cargo binary'si önceki Aşama 2 karşılaştırması olarak korunur.
# Aşama 3b

CarbonPlot kökünden:

```powershell
python -X utf8 tools/equivalence/extract_stage3b.py --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3b
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3b
```

Kaynak kod/hash/satır dilimleri ve sınır dönüşümleri reproducible extraction
ile doğrulanır. `--check` dosya yazmaz. Üretim kopyalarını yeniden üretmek için
aynı komutta `--check` kaldırılır; yalnız CarbonPlot altına yazar.
Ara taşıma adımları: parser→analysis, grid→axes, helpers→main; her adımın
ardından `cargo test -p carbonplot-core` çalıştırılır.
Raw probe'lar production kaynak kopyalarının private f64 alanlarını gözler;
public API'ler gerçek core dependency'sinden ayrıca karşılaştırılır.
Sıcaklık hostu test projesinde derlenen orijinal katalog fonksiyonuna delege eder.
Orijinal PyO3 extension/Qt host derlenmez veya çalıştırılmaz.
Kanıt ve sınırlar: `docs/STAGE3B_VALIDATION.md`.

# Aşama 3c-2

CarbonPlot kökünden:

```powershell
python tools/equivalence/extract_stage3c2.py --check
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
python tools/equivalence/extract_stage3d.py --check
cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3d
cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3d
```

The extraction checks three pinned Rust sources and six Python expectation
sources without writing to Datenburg. The oracle compiles the pure source
slices under CarbonPlot, compares complete JSON strings and error text, and
checks atomic rejection and snapshot/restore round-trips. Core-dependent
kernels were verified in earlier stages. Python/Qt transport and UI are not
compiled. See docs/STAGE3D_VALIDATION.md for scope and limits.
