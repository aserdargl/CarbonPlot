# Aşama 2 doğrulama — 14 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

Sonuç: taşınan hesap gövdeleri kaynakla metin eşitliğinde; aşağıdaki sınırlı
karşılaştırma kümesinde f64 bit farkı, geometri byte farkı veya hata metni farkı
bulunmadı. Bütün olası girdiler/platformlar için eşdeğerlik iddiası değildir.

Ortam: Windows `x86_64-pc-windows-msvc`, rustc 1.96.0
`ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96`, LLVM 22.1.2,
cargo 1.96.0. Çözülen sürümler: rayon 1.12.0, serde_json 1.0.154;
ana workspace ve aracın Cargo.lock dosyaları saklanır. serde_json özellikleri
kaynaktaki float_roundtrip/arbitrary_precision/preserve_order/raw_value ile aynıdır.

## Çalıştırılan kontroller

| Komut (CarbonPlot kökünde) | Sonuç |
|---|---|
| `python tools/equivalence/verify_sources.py` | PASS; kaynak SHA-256, oracle dilimleri, sınır uyarlamaları dışında core hesap gövdeleri, iki distribution kaynak testi, frozen fixture hash/byte eşitliği |
| `cargo test -p carbonplot-core` | 13 test geçti; 0 başarısız; doc-test 0 |
| `cargo clippy -p carbonplot-core -- -D warnings` | Başarılı; uyarı yok |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml` | Debug PASS; 108.421 karşılaştırma grubu, fark yok |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml` | Release PASS; aynı sayılar, fark yok |

Aracın çıkışı (her iki profil):

```text
PASS: seed=0x434152424f4e0002; 2059 datasets; 81920 lerp cases; 108421 comparisons; zero mismatches (raw f64 bits including NaN/gaps, JSON bytes, errors)
```

Sayaç, tekil f64 sayısı değildir: scalar karşılaştırmaların yanı sıra bütün raw
Distribution vektörü ve JSON sonucu karşılaştırmalarını birer grup sayar.

## Eşdeğerlik yöntemi

`tools/equivalence/` ayrı Cargo projesidir. `original_numeric.rs` ve
`original_distribution.rs`, PROVENANCE.md'deki satır/hash ile doğrulanan
Datenburg saf fonksiyonlarının değiştirilmemiş kopyalarıdır. Python/NumPy
girişlerini derlemek gerekmez. Kaynak dizininde build/test/GUI çalıştırılmadı;
bütün oluşturma, derleme ve test çıktıları CarbonPlot altındadır.

Public core fonksiyonları gerçek crate dependency'sinden çağrılır. Orijinal
ve üretim Distribution private alanları için aynı salt-okuma probe'u eklenir;
üretim probe'u core distribution.rs dosyasını `include!` eder. Böylece JSON'un
NaN/inf → null dönüşümünden önce values, altı summary değeri, outliers,
coordinates, density, outline ve segments alanlarının tüm f64 `to_bits()`
sonuçları, uzunlukları ve sıraları karşılaştırılır. Gap NaN'ları ve signed-zero
dahil hiçbir tolerans veya NaN normalleştirmesi uygulanmaz. geometry_json
ayrıca public core API üzerinden çağrılır; JSON değerleri ve UTF-8 byte'ları
karşılaştırılır. Hata olduğunda sonuç/hata metni de karşılaştırılır.

Sabit xorshift64 tohumu `0x434152424f4e0002` ile 2.048 veri kümesi üretilir:
0..64 uzunluk, orta ölçekli signed değerler, 1e12 çevresinde küçük farklar,
rastgele f64 bit desenleri ve sıfır/NaN/inf/subnormal/tekrarlı değer karışımları.
Ek 11 sabit küme: boş, tek eleman, ±0, nonfinite, cancellation, overflow,
karşıt uç değerler, subnormal, singular KDE ve kaynak outlier örneği.
Her kümede compensated/mean, boş değilse yedi percentile noktası ve
box/violin geometri sonuçları karşılaştırılır. Series count 0..11 taranır.
16.384 rastgele bit üçlüsü için rastgele t ile t=0/1/.25/.75 kullanılarak
81.920 lerp karşılaştırması yapılır. Bu RNG Python fixture RNG'sinin yerine
geçtiği iddiasını taşımaz; her iki Rust implementasyonuna aynı yeni girdiyi verir.

## Test aktarımı ve kritik davranışlar

- Kaynak plot_distribution.rs:246–271 test modülü iki testiyle birebir alındı.
- accurate_numeric.rs:286–307 içindeki finite_scale_and_cancellation testinin
  taşınan mean/lerp beklentileri alındı. Trapezoid beklentileri ve
  decimal_locale_and_ambiguity testi, test ettikleri fonksiyonlar kapsam dışı
  olduğundan alınmadı; NumPy/PyO3 bağımlılıkları core'a eklenmedi.
- Yeni testler: boş/tek eleman, NaN/±inf, gap filtreleme, signed-zero bitleri,
  lerp uç noktaları, boş percentile'ın mevcut panic önkoşulu, singular KDE
  ortak hata türü/metni ve 100 koordinatlı/201 outline noktalı tekil violin.
  Kaynak percentile `[-0.0]` için median kesrinde +0 üretir; bu davranış korundu.
- Sahte birim resolver'ı alias, sıcaklık dışı boyut, bilinmeyen/boş/whitespace
  birim ve affine doğrulamasını test eder. Gerçek C/F tablosu kullanılmaz.
- Executor 0/9/usize::MAX worker reddini, bounded varsayılanı, Arc pool
  enjeksiyonunu ve oversized enjekte havuz reddini test eder. 99 bağımsız
  veri kümesinde ordered parallel collect ile numerik f64 byte'ları ve
  box/violin JSON byte'ları 1/2/4 worker arasında birebir eşittir. Her kümenin
  içindeki orijinal toplamalar sıralı kalır; arbitrary Rayon reduction için
  determinizm sözü verilmez.

## Korunan kapsam ve açık işler

Golden JSON değiştirilmedi/üretilmedi: SHA-256
`4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`;
kaynak dosyayla byte eşitliği doğrulandı. Bu, henüz taşınmamış 3D raster
testlerinin çalıştırıldığı anlamına gelmez. Workbook/Qt codec ve Datenburg
entegrasyonu yapılmadı. Desktop pencere eklenmedi. Core unsafe yasağı etkin;
bağımlılık ağacında PyO3, numpy, Qt veya windows crate'i yoktur.

Açık kararlar: bağımsız gerçek birim kataloğu sağlayıcısı, ortak numerik crate
paket/lisans sahipliği, sonraki Workbook/Qt codec ve host entegrasyonu.
