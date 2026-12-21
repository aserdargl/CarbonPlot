# Aşama 3c-2 doğrulama — 14 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

Bilimsel plan, tekrar grupları/SD/SE/CI95/PCHIP bandları, yedi fiziksel fit,
contour ve eski science surface planı carbonplot-core'a taşındı. Aşağıdaki
sınırlı girdi kümesinde fark bulunmadı; bütün girdiler/platformlar için genel
eşdeğerlik iddiası değildir. Datenburg yalnız okundu; orada dosya yazma,
build/test/GUI çalıştırma veya Python host modülü import etme yapılmadı.

Ortam: Windows x86_64-pc-windows-msvc, rustc/cargo 1.96.0;
serde 1.0.229, serde_json 1.0.154, rayon 1.12.0. Her iki Cargo.lock değişmedi.
JSON float_roundtrip/arbitrary_precision/preserve_order/raw_value korunur.

## Kontroller

Tüm komutlar CarbonPlot kökünde çalıştırıldı.

| Komut | Sonuç |
|---|---|
| `cargo test -p carbonplot-core` | PASS; 48 unit + 7 stage3a + 9 stage3b + 11 stage3c1 + 4 stage3c2 = 79; doc-test 0 |
| `cargo test -p carbonplot-core --release` | PASS; aynı 79 test |
| `cargo clippy -p carbonplot-core -- -D warnings` | PASS |
| `cargo clippy -p carbonplot-core --all-targets -- -D warnings` | PASS |
| `cargo fmt --check` | PASS |
| `python tools/equivalence/extract_stage3c2.py --check` | PASS; science ve iki Python testinin SHA-256'sı, production/oracle gövdeleri, görünürlük/birim/API uyarlamaları |
| `python tools/equivalence/extract_stage3a.py --check` | PASS |
| `python tools/equivalence/extract_stage3b.py --check` | PASS |
| `python tools/equivalence/extract_stage3c1.py --check` | PASS |
| `python tools/equivalence/verify_sources.py` | PASS; önceki kaynak/gövde ve frozen fixture hash/byte eşitliği |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3c2` | PASS; debug/release output identical |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3c2` | PASS; aşağıdaki çıktı |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml` | Önceki Aşama 2 regresyonu PASS; 108421 karşılaştırma, fark yok |
| `cargo tree -p carbonplot-core --edges normal` | serde/serde_json/rayon; PyO3/numpy/Qt/windows yok |
| `git diff --check` | PASS |

```text
PASS: seed=0x434152424f4e3c02; 5637 science plans; 170 contour/surface plans; 144 raw probes; 1379 fit-note error groups; zero f64-bit/JSON-string/error-text mismatches
```

Sayaçlar vaka gruplarıdır; tekil f64/JSON alan sayıları değildir. 1379 hata
notu grubu 5637/170 plan karşılaştırmasının içindedir, ayrı ek plan değildir.
Public Value girişinin kaynakta fatal Err dalı yoktur. Hata metinleri kaynak
fit sonuçları/fit_notes ve invalid contour/surface note alanları içinde tam
string eşitliğiyle sınanır; yeni JSON parse girişi veya hata prefix'i eklenmedi.

## Kaynak ve sayısal eşdeğerlik yöntemi

`extract_stage3c2.py` sabit SHA-256 ile science kaynağının 13–2374 hesap
satırlarını ve 2375–2575 testlerini okur. Production dört modüle ayrılır;
imports/görünürlük, Result giriş sınırı ve UnitResolver parametre iletimi
dışında hesap gövdeleri korunur. Satır/hash hedef tablosu PROVENANCE.md'dedir.
Orijinal 13–2374 dilimi değiştirilmeden ayrı standalone oracle olarak derlenir.
Kaynak dosyada doğrudan PyO3/Qt kodu yoktur; orijinal katalog çağrısı oracle'da
korunur. Tam Datenburg extension'ı host bağımlılıkları nedeniyle burada
derlenmedi; **derlenemeyen saf science kernel'i yoktur**.

Oracle sıcaklık hostu önceki hash-pinned orijinal graphcalc units.rs katalog
fonksiyonunu CarbonPlot altında çağırır. Production UnitResolver aynı
scale/offset bitlerini ve aynı hata Display metnini alır. Çarpma/toplama sırası
`slope_k * x + offset_k` korunur. Core üretim bağımlılığında katalog bulunmaz;
sınırlı test resolver'ı yalnız testte derlenir. Katalog mesajını değiştiren
başka host sağlayıcısına otomatik metin uyumluluğu vaat edilmez.

Public sonuçlar gerçek carbonplot-core dependency'sinden alınır. Bütün JSON
string'i (alan sırası dahil) tam eşit, her sayısal alan ayrıca recursive
as_f64/to_bits eşittir. Production'ın aynı dilimlerinden türetilen birleşik
probe kopyası public sonuçla ayrıca karşılaştırılır; --check production
modüllerini ve probe kopyasını birlikte yeniden türetip denetler.
`science_probe.rs.inc` iki tarafa aynı gözlemciyi ekler: JSON öncesi PCHIP
0/1/16/56 örnek, df=0/1/2/29/30/31/100/10000 Student-t, compensated toplam,
R²/RMSE, exponential normalize çözümü, her üç modun aggregate raw x/y/raw_y/
share_pct değerleri, eksik hücre doldurma ve 25 bicubic örnek to_bits ile
karşılaştırılır. NaN/signed-zero normalleştirmesi veya tolerans kullanılmaz.
Bu probe bütün fit ara değişkenlerinin tek tek gözlendiği iddiası değildir;
fitlerin tüm public sayısal sonuçları ve örnek noktaları JSON üzerinden sınanır.

Xorshift64 seed `0x434152424f4e3c02`: 96 tur, 2..9 örnek, büyük origin
1e12+.25*i veya normal X; rastgele f64 bitleri, ±0, constant ve pozitif/üstel/
sigmoid Y; üç tekrar, iki ayrı temper ve disabled seri, Y2; tüm yedi fit ×
K/°C/°F/mK/boş/m/C/bilinmeyen birim; TR/EN, numeric/categorical/log,
none/sd/se/ci95 ve line/grouped_bar/heatmap/stacked_bar politikaları döner.
Sekiz ek veri kümesi: boş, tek -0, ±0, NaN/±inf, tek 1, subnormal,
±1.7e308, ortada NaN gap; her fit ve replicate modundan geçirilir.
Raw gözlemci nonfinite bitleri JSON'un null dönüşümünden önce de görür.
Bu yeni sabit seed, Python testlerinin bir RNG tarifinin yerine sunulmaz;
Python science saf girdileri ayrıca doğrudan testlere çevrilmiştir.

40 grid × contour/surface × linear/log; 2..6 grid, null delikler/tümü null,
constant/±0/pozitif-negatif hücreler, 0..39 contour seviyesi ve değişen kamera.
Beş ek eksik/boş/tek hücre/ragged request ve varsayılan girişler de sınanır.
Toplam 170 contour/surface planında doldurma, çizgi stitching sırası,
bandlar, projeksiyon, yüzey quad sırası, shade, vertex/etiket sonuçları dahil
bütün çıktı karşılaştırılır. Kaynağın sabit 56×44 ve 28×22 örneklemesi korunur.

## Parçalı aktarım ve testler

`groups` → `fits` → `all` adımlarıyla taşındı; her adımın ardından tam
`cargo test -p carbonplot-core` geçti (sırasıyla 70, 70 ve 75 test).
Sonra Python saf beklentilerinden dört integration testi eklendi; toplam 79.
İlk Clippy denemesinde özgün range/index döngüleri ve tuple türü uyarı verdi;
yerel lint istisnalarıyla ifadeler korunarak son iki Clippy komutu geçti.
İlk oracle üretiminde observer dosyasının UTF-8 BOM'u rustfmt tarafından
reddedildi; okuyucu utf-8-sig yapıldı ve hash/gövde denetimi tekrar geçti.
Bu başarısız denemeler eşdeğerlik kanıtı olarak sayılmadı.

Kaynak beş Rust testi: tekrar SD/SE/CI95 ve false merge, fiziksel fit/zero-tail,
contour/surface geometri, geçersiz sıcaklık birimi/mK, K/C/F aktivasyon enerjisi.
Python portları: P20 500/530/560 → mean530 SD30 ve SE/CI95; disabled sonrası
n2 mean515, tüm grup disabled, duplicate410/430→420, temper/ad sırası;
linear/poly2/poly3/power R²>.9999, exp P20/Single R²>.99 + başarısız seri notu;
altı ondalıklı Arrhenius Ea25 K/C, dört ondalıklı Boltzmann R²>.999;
14 contour seviyesi/15 edge, varsayılan surface kamera ve 16 raw vertex.
Ek host hatası testi özgün mesajın fit_notes içinde korunduğunu doğrular.

INVENTORY'deki all_types sample SD, büyük origin fit, gap/error segmentleri,
iki ayrık band, zero-origin ve zero/overflow span saf beklentileri önceki
`tests/stage3b.rs` içinde zaten port edilmiştir; debug/release'te tekrar geçti.
Bu testler taşındığı için yinelenmedi; Qt/NumPy lifecycle kısmı çalıştırılmadı.

Frozen `fixtures/carbon_plot_3d_raster_golden.json` yeniden üretilmedi/değişmedi:
SHA-256 `4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`.
Önceki **10/10 golden × 1/2/4/8 worker**, debug ve release testlerinde geçti.
Bu rasterlar scene3d regresyonudur; science'ın eski surface planına ayrı
raster golden iddiası değildir. Science planı yukarıdaki oracle ile sınanır.

## Ertelenenler ve açık işler

PyO3 Layout/facade bağlantısı, Python exception sınıfı/GIL/NumPy transport,
Qt painter/font/export/hit/HUD/widget/legend etkileşimi, workspace ayar/pencere
persistence ve GPU viewer bu saf taşımanın kapsamı dışında kaldı. Datenburg
çağrı noktaları değiştirilmedi. Yeni desktop/pencere oluşturulmadı.
Core `#![forbid(unsafe_code)]` korundu; yeni dependency eklenmedi.
Bağımsız gerçek birim kataloğu sahibi, ortak paket/lisans sahipliği,
Workbook/Qt codec paketlemesi ve host adaptörü entegrasyonu açık kalır.
