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
