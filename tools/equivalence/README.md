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
