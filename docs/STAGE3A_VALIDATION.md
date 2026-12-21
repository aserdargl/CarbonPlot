# Aşama 3a doğrulama — 14 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

Sonuç: coordinates, labels, picking, navigation ve saf paint hesapları taşındı.
Aşağıdaki sınırlı veri kümelerinde sıfır f64 bit/string/byte farkı bulundu.
Tüm girdiler veya tüm platformlar için eşdeğerlik iddiası değildir.

Ortam: Windows x86_64-pc-windows-msvc; rustc/cargo 1.96.0, serde 1.0.229,
serde_json 1.0.154, rayon 1.12.0; Python NumPy 2.5.4. İki Cargo.lock saklanır.
serde_json float_roundtrip/arbitrary_precision/preserve_order/raw_value aynıdır.

## Çalıştırma kanıtı

Aşağıdaki kontroller CarbonPlot kökünden çalıştırıldı. Windows'ta tekrar
çalıştırırken Cargo çıktı kökü ve sabit girdi için şu yolları kullanın.

```powershell
$env:CARGO_TARGET_DIR = 'C:/test/test_carbonplot/temp_test_x/cargo_equivalence_x'
$inputs = 'C:/test/test_carbonplot/test_assets/carbonplot/stage3a/stage3a_inputs.json'
```

| Komut | Sonuç |
|---|---|
| `python tools/equivalence/extract_stage3a.py --check` | PASS; altı kaynak hash'i, kaynak aralıkları, açık sınır dönüşümleri ve rustfmt sonrası tüm kopyalar birebir |
| `python tools/equivalence/verify_sources.py` | PASS; Aşama 2 kaynak/test gövdeleri ve frozen golden hash/byte eşitliği |
| `python tools/equivalence/generate_stage3a_inputs.py` | PASS; NumPy 2.5.4, seed 413, 21 kaynak tarifi veri kümesi, 2079 sorgu |
| `cargo test -p carbonplot-core` | PASS; 23 unit + 7 integration = 30 test; 0 hata; doc-test 0 |
| `cargo clippy -p carbonplot-core -- -D warnings` | PASS |
| `cargo clippy -p carbonplot-core --all-targets -- -D warnings` | PASS |
| `cargo fmt --check` | PASS |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3a -- --pinned $inputs` | Debug PASS; aşağıdaki çıktı |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3a -- --pinned $inputs` | Release PASS; aynı çıktı |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml` | Aşama 2 regresyonu PASS; 108421 karşılaştırma grubu, fark yok |

```text
PASS: NumPy seed=413; 21 source-recipe datasets; 2079 indexed/original/scan queries; seed=0x434152424f4e0003; 2048 coordinate/navigation/identity/label/heatmap/marker/path/stamp rounds; 4 JSON error cases; zero bit/string/byte mismatches
```

## Yöntem ve kapsam

Oracle'lar PROVENANCE'daki sabit SHA-256 ile doğrulanan orijinal kaynak
dilimleridir. Public üretim API'leri gerçek carbonplot-core dependency'sinden
çağrılır. Salt-okuma extraction denetimi kaynak/oracle/production gövdelerini,
yalnız belgelenen sınır uyarlamaları ve rustfmt dışında eşit tutar. Bütün input,
build ve test çıktıları CarbonPlot altındadır. Datenburg'a dosya yazılmadı;
orada build/test/GUI çalıştırılmadı, Python host modülleri import edilmedi.

Picking: özgün `test_index_equals_complete_scan_across_views_and_sources`
tarifi NumPy default_rng(413) ve aynı draw sırasıyla üretildi. N=255/256/4096;
random/sorted/vertical/coincident/high_origin/gaps/log_values; ters ikinci seri;
üç viewport × 32 sorgu + domain/ters domain/1e-15 span. 2079 sorgunun her biri
core indeks/scan, orijinal indeks ve orijinal tam tarama ile karşılaştırılır.
Tuple kaynak indeksleri, dört f64'ün to_bits sonuçları ve serde JSON string'i
aynıdır. NaN source'lar host JSON temsili gibi null gap olur; raw nonfinite
sorgular ayrıca Rust testinde scan semantiğine göre kontrol edilir.

Diğer modüller: xorshift64 `0x434152424f4e0003` ile 2048 tur; linear/log,
reverse ve axis break projeksiyonları, iki yön map, box bounds, binding identity,
32 marker/candidate label layout, rastgele f64 bitli heatmap hücreleri,
0..4 palet stop'u, linear/log renkler, heatmap adayları, marker mode/count/clip,
32 noktalı gap/re-entry/duplicate yol elemanları ve clipped kaynak noktaları,
sprite source-over karşılaştırılır. Haritalar/etiket kutuları/path/marker/bounds
ve etkin heatmap limitleri raw to_bits ile, renk/stamp u32/byte'ları tam eşitlikle
denetlenir; JSON üreten map/identity/pick/label/heatmap sonuçları ayrıca aynı
serde string'iyle karşılaştırılır. Tolerans veya NaN normalleştirmesi yoktur.
Box-zoom bozuk JSON, eksik/null projection ve geçersiz viewport için dört hata
sonucu eski serde prefix'i ve tam Display metniyle aynıdır.
`new_identity` zaman/process/counter içerdiğinden iki çağrının aynı string olması
beklenmez; kaynak gövdesi eşitliği doğrulanır. Deterministik series_identity
string'leri doğrudan karşılaştırılır.

## Test aktarımı

Kaynak Rust testleri: coordinates 3, labels 2, navigation 4, paint stamp 1;
hepsi taşındı. Picking kaynak dosyasında Rust testi yoktur. Önceki 13 teste
eklenen bu 10 test ve yedi integration testi toplam 30'dur.

Integration: INVENTORY'deki tie (series,index)=(1,1023), nextafter radius,
NaN/inf/negatif radius; replacement/mutation/sıra/style/JSON yeniden kurma,
boş kaynak ve nonfinite query; eşik/gap/ters/dejenere viewport; 100001'inci
kaynak noktasının azaltılmadan pick edilmesi; bilinen koordinat pikselleri,
invalid domain ve overflow span; heatmap boş shape, inclusive kenar/gap/ters
painter sırası, ties-even ve nonfinite hücreler; 257×389 heatmap renk JSON'unun
1/2/4 worker eşitliği; marker [0,5,10] seçimi, nötr path gap/duplicate hesabı.
Formula tabanlı Rust edge testleri özgün NumPy RNG parity'sinin yerine geçmez;
RNG tarifi yukarıdaki ayrı araçta korunur.

## Ertelenenler ve kanıtın sınırı

Qt/PyO3 modüllerinin bütünü bu standalone core'da derlenmez: yasaklanan
host bağımlılıkları ve Qt byte sözleşmeleri dışarıda bırakılmıştır. Alternatif
kanıt, orijinal saf dilimlerin CarbonPlot oracle'ında debug/release derlenmesi,
hash/gövde denetimi ve yukarıdaki bit/string karşılaştırmalarıdır.
Qt QPainterPath/QDataStream encode_path byte son eki, QPicture marker_picture,
tiles ve codec çağıran path girişleri adaptöre ertelendi; INVENTORY kaydı var.
Nötr path prefix/clipping hesaplarının eşitliği Qt decode/pixel parity kanıtı
değildir. QColor/QRectF/font, palet kataloğu, QImage/SVG export, Layout cache
invalidation ve NumPy ownership/lifecycle host testleri çalıştırılmadı.
Core PickIndex immutable request geometrisi için kurulur; request değiştiğinde
yeni indeks oluşturma sorumluluğu hostta kalır.

Frozen `carbon_plot_3d_raster_golden.json` SHA-256:
`4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`;
byte eşitliği korundu, dosya/içindeki 10 golden hash değiştirilmedi.
`cargo tree -p carbonplot-core`: PyO3/numpy/Qt/windows yok; lib.rs
`#![forbid(unsafe_code)]` etkin. Desktop/pencere değişikliği yoktur.
Açık işler: Qt/Python adaptörleri ve host cache entegrasyonu, daha önce açık
kalan bağımsız birim kataloğu/paket-lisans sahipliği ve Workbook paketlemesi.
