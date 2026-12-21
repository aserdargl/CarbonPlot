# Aşama 3b doğrulama — 14 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

Analiz/metin/PCHIP, axes ve main_plot saf kernel'leri core'a taşındı.
Aşağıdaki sınırlı girdi kümesinde sıfır f64 bit, JSON string ve hata metni
farkı bulundu. Tüm girdiler/platformlar için eşdeğerlik iddiası değildir.

Ortam: Windows x86_64-pc-windows-msvc; rustc/cargo 1.96.0,
rustc commit ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96, LLVM 22.1.2;
serde 1.0.229, serde_json 1.0.154, rayon 1.12.0. Mevcut Cargo.lock'lar
değişmedi. float_roundtrip/arbitrary_precision/preserve_order/raw_value korunur.

## Çalıştırılan kontroller

Tüm komutlar CarbonPlot kökünde çalıştırıldı; Datenburg yalnız okundu.

| Komut | Sonuç |
|---|---|
| `cargo test -p carbonplot-core` | PASS; 38 unit + 7 Aşama 3a integration + 9 Aşama 3b integration = 54; 0 hata; doc-test 0 |
| `cargo clippy -p carbonplot-core -- -D warnings` | PASS |
| `cargo clippy -p carbonplot-core --all-targets -- -D warnings` | PASS |
| `cargo fmt --check` | PASS |
| `python -X utf8 tools/equivalence/verify_sources.py` | PASS; Aşama 2 source/oracle/body, frozen golden SHA-256/byte eşitliği |
| `python -X utf8 tools/equivalence/extract_stage3a.py --check` | PASS; önceki source/sınır/rustfmt eşitliği |
| `python tools/equivalence/extract_stage3b.py --check` | PASS; 4 Rust + 2 Python source hash'i; production/oracle/probe dilimleri, sınır uyarlamaları ve rustfmt eşitliği |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3b` | Debug PASS; aşağıdaki çıktı |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3b` | Release PASS; aynı çıktı |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml` | Aşama 2 regresyonu PASS; 108421 karşılaştırma, fark yok |
| `cargo tree -p carbonplot-core` | Yalnız serde/serde_json/rayon kapanımı; PyO3/numpy/Qt/windows yok; lib.rs forbid(unsafe_code) korunur |

```text
PASS: seed=0x434152424f4e030b; 768 analysis; 1742 main; 1408 axes; 128 raw PCHIP/main/grid rounds + 6 edge datasets; 18 catalog labels; 4 JSON errors; 7 clipboard cases; zero f64-bit/JSON-string/error mismatches
```

Sayaçlar API vaka gruplarıdır, tekil f64 sayıları değildir. Main sayısına
ek dört geçersiz request de karşılaştırılır; çıktı sayacına dahil değildir.
Serde sayıları özyinelemeli as_f64/to_bits ile, JSON nesneleri ayrıca
to_string tam eşitliğiyle karşılaştırılır; hata sonuçlarında Display metni eşittir.

## Taşıma ve test kanıtı

Üç büyük dosya parser→analysis, grid→axes, helpers→main adımlarıyla taşındı;
her adımda core testleri çalıştırıldı. Ara grid/helpers aşamalarının henüz
kullanılmayan import/kernel uyarıları tamamlanan modüllerde yoktur.
İlk helper diliminde MainPaths tipi eksikti; kaynaktaki :228 type alias'ı
dahil edilip helper adımı yeniden test edilerek geçti. Sonraki tam modül
ve tüm paket testleri geçti. İlk araç denemesinde Windows cp1254 subprocess
kodlaması hata verdi; extraction UTF-8 pipe kullanacak şekilde düzeltildi.
Bu denemeler eşdeğerlik kanıtına sayılmadı.

Kaynak carbon_plot.rs içindeki 6, axes içindeki 9 Rust testi taşındı;
main kaynakta Rust testi yoktur. Dokuz yeni integration testi INVENTORY'deki
histogram/box/violin/KDE/quartile/source_index/sample SD/large-origin fit,
gap/error/band/marker/zero-origin/zero-span/overflow/tick-multiplier/XYZ wire
ve axes scale saf beklentilerini doğrular. Histogramın dört sabit NumPy
auto counts/edges örneği NumPy 2.5.4 ile CarbonPlot'ta kontrol edildi;
Rust'ta kaynak 1e-13 toleransı korunur. SD/fit ve sıcaklık pozisyon testlerinin
kaynak toleransları ile oracle'ın toleranssız bit eşitliği farklı kontrollerdir.

## Oracle yöntemi ve kapsam

`tools/equivalence` bağımsız Cargo projesidir. Sabit kaynak SHA-256'ları,
satır dilimleri ve açık sınır dönüşümleri PROVENANCE.md ve extraction
aracında kayıtlıdır. Axes/main oracles hesap gövdelerini aynen derler.
Analiz oracle'ında PyO3 import/anotasyonları çıkarılır, PyValueError/PyResult
yalnız String hata sınırına çevrilir; serde parse/serialize ve analiz gövdeleri
korunur. Tam orijinal Python extension derlenmedi; bütün saf bağımlılık
kapanımı derlendi. Derlenemeyen saf kernel yoktur.

Public analiz/parse/main/axes API'leri gerçek core crate dependency'sinden
çağrılır. Analiz raw probe'u JSON dönüşümünden önce tüm x_positions,
series x/y/raw_y/share_pct/smooth/min/max/sum, heatmap cells/raw_cells/min/max,
KPI min/max/mean/min_positive bitlerini toplar. Ayrı PCHIP probe'u raw nonfinite
değerleri de görür. Main private padding/histogram/fit değerleri ve public
prepare_render tam retained path f64 bitleri/None gap'leri karşılaştırılır.
Production probe kopyaları kaynak extraction'ın aynı dönüşümleridir;
--check gerçek production dosyasıyla birlikte hepsini yeniden doğrular.

Xorshift64 seed 0x434152424f4e030b ile 128 tur: 2..32 örnek,
linear veya 1e12+.25*i X; rastgele f64 bitleri, sıfır, constant, büyük origin
ve signed orta ölçekli Y. Histogram private probe'una nonfinite/|y|>=1e15
yerine 0 verilen sınırlı veri gider; public main API'si orijinal Y'yi alır.
Her tur bütün 13 chart type, periyodik XYZ/camera/band, hata çubukları,
prepare/prepare_render, style/reframe ve rename sonuçlarını karşılaştırır.
Altı ek sabit küme: boş, -0, ±0, NaN/±inf, subnormal, ±1.7e308;
her biri 13 main type ve raw PCHIP karşılaştırmasına gider.

Analiz: her tur raw/row_max_pct/first_pct/total_share_pct ve bilinmeyen
normalization fallback; rows/cols orientation, TR/EN, disabled series,
48 PCHIP sample ve manual binding. JSON bozuk/null/array/sayısal hücre
hataları dört ayrı vaka; clipboard boş, TSV, quoted tab/escaped quote,
CRLF, CSV, semicolon, space ve Unicode içeren yedi metindir.

Axes: her tur 11 unit label × numeric/categorical, chart type, log X/Y/Y2,
reverse X/Y, minor/superscript, bağımsız Y2, none/auto/manual break ve invalid
range, beş top-X mode. Nice/grid raw bitleri ve tick label string'leri de
karşılaştırılır. Sıcaklık test hostu CarbonPlot altında derlenen orijinal
graphcalc units.rs fonksiyonuna delege eder; 18 label için scale/offset bitleri
ve hata metni ayrıca karşılaştırılır. Fahrenheit slope'u 5/9 sabitiyle
yaklaştırılmaz: orijinal to_base(1)-to_base(0) yuvarlaması korunur.
Core production kataloğu içermez. Core unit-test hostu test-only sınırlı
sağlayıcıdır; oracle hostu gerçek kaynak katalog fonksiyonunu kullanır.

## Sınırlar ve ertelenenler

PyO3 exception sınıfı/GIL/NumPy transport, Qt painter/export ve widget lifecycle
çalıştırılmadı. Layout/scene/science/workbook taşınmadı; mevcut Datenburg layout
çağrıları değiştirilmedi. Yeni saf analiz JSON API'si bu entegrasyon için hazırdır;
carbonplot-py adaptör kurulumu sonraki aşamadır. Main harita sağlayıcısını
çağırmaz; opak map_scene taşır. Bağımsız gerçek birim katalog sahibi açık kalır.

Frozen golden hash'i değişmedi:
`4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`.
Bu, henüz taşınmamış 3D raster testlerinin geçtiği anlamına gelmez.
Datenburg altında dosya oluşturma/değiştirme/silme, build/test/GUI veya Python
host import'u yapılmadı. Desktop/pencere işi olmadığı için pencere kalıcılığı
kuralını uygulayacak yeni pencere bulunmuyor.
