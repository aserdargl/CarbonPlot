# Aşama 1 doğrulaması — 14 Kasım 2026

Tüm komutların çalışma dizini `D:/MySoftware/CarbonPlot`; Datenburg altında build/test/uygulama/GUI çalıştırılmadı.

| Kontrol | Sonuç |
|---|---|
| `cargo check -p carbonplot-core` | Başarılı; boş lib, dependency yok |
| `cargo metadata --no-deps --format-version 1` | Tek workspace/default üye carbonplot-core; target ve build dizini CarbonPlot/target |
| README satır sayısı | Tam 10 |
| crates altındaki Rust kaynakları | Yalnız carbonplot-core/src/lib.rs; tek içerik forbid(unsafe_code) |
| carbonplot-py | Yalnız Cargo.toml; workspace dışında; PyO3 henüz eklenmedi |
| Fixture | Kaynak/kopya ham byte eşit; SHA-256 `4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943` |
| Frozen raster oracle | JSON içinde aynı 10 kayıt; yeniden üretim yapılmadı |
| Git oracle byte koruması | .gitattributes ile fixture için text normalizasyonu kapalı; Git index blob’u da kaynakla byte eşit |
| Kaynak izi | PROVENANCE içindeki 39 dosyanın ham SHA-256 değeri son kontrolde aynı |
| PyO3 metot kapsamı | Kaynak sırasıyla Layout 56 metot + main_transport_conversions alan getter’ı, Workbook 6, Scene3D 11; sözleşme listesiyle birebir |
| Serbest fonksiyonlar | 6 gerçek pyfunction; üç sınıfla toplam 9 capability |
| Adaptör sınırı | Fixtures altında Python test kodu yok; carbon_plot*.rs uygulama kaynakları taşınmadı |

Bu doğrulama sayısal implementasyon parity testi değildir. Golden raster üretilmedi ve Datenburg testlerinin geçtiğine ilişkin yeni iddia yoktur. Desktop pencere oluşturulmadığından pencere persistence çalıştırma testi bu aşamada uygulanmaz; ileriki ürün için zorunluluk DECISIONS kaydındadır.
