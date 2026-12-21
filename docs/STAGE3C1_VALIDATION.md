# Aşama 3c-1 doğrulama — 14 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

Retained f64 sahne/topoloji/kamera/malzeme, CPU depth raster/picking,
validate_view/raster_plan ve GPU binary payload carbonplot-core'a taşındı.
Aşağıdaki sınırlı girdilerde kaynakla sıfır fark bulundu; bütün girdiler veya
platformlar için eşdeğerlik iddiası değildir.

Ortam: Windows x86_64-pc-windows-msvc; rustc 1.96.0,
commit ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96, LLVM 22.1.2.
serde 1.0.229, serde_json 1.0.154, rayon 1.12.0; önceki serde_json
float_roundtrip/arbitrary_precision/preserve_order/raw_value özellikleri korunur.
sha2 0.10.9 yalnız golden testinin dev-dependency'sidir; iki Cargo.lock saklanır.

## Çalıştırılan kontroller

Tüm komutlar CarbonPlot kökünde; Datenburg yalnız okunmuştur.

| Komut | Sonuç |
|---|---|
| `cargo test -p carbonplot-core` | PASS; 43 unit + 7 stage3a + 9 stage3b + 11 stage3c1 = 70 test; 0 hata |
| `cargo test -p carbonplot-core --release` | PASS; aynı 70 test; 0 hata |
| `cargo clippy -p carbonplot-core -- -D warnings` | PASS |
| `cargo clippy -p carbonplot-core --all-targets -- -D warnings` | PASS |
| `cargo fmt --check` | PASS |
| `python tools/equivalence/extract_stage3c1.py --check` | PASS; iki Rust + beş Python source SHA-256; tüm production/oracle dilimleri ve açık sınır dönüşümleri rustfmt sonrası birebir |
| `python tools/equivalence/extract_stage3a.py --check` | PASS; önceki dilimler değişmedi |
| `python tools/equivalence/extract_stage3b.py --check` | PASS; önceki dilimler değişmedi |
| `python tools/equivalence/verify_sources.py` | PASS; önceki source/body denetimi ve frozen golden hash/byte eşitliği |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3c1` | Debug PASS; aşağıdakiyle aynı çıktı |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3c1` | PASS; aşağıdaki çıktı |
| `cargo tree -p carbonplot-core --edges normal` | Yalnız serde/serde_json/rayon kapanımı; PyO3/numpy/Qt/windows yok |

Debug ve release oracle çıktısı:

```text
PASS: seed=0x434152424f4e3c01; workers=1/2/4/8; 32 scenes; 1792 frames+RGBA; 14224 picks; 896 GPU metadata+payloads; 1285 errors; zero f64-bit/JSON-string/RGBA/payload mismatches
```

## Frozen golden ve test aktarımı

`fixtures/carbon_plot_3d_raster_golden.json` değiştirilmedi veya yeniden
üretilmedi. Dosya SHA-256:
`4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`.
Kaynak Python _matrix formülleri aynı işlem sırasıyla Rust'a çevrildi:
120×120 smooth ve 300×300 steep, 760×500 RGBA, varsayılan kamera,
minor_grid=true; surface/surface_wire/line_points/points/hidden_line.
**10/10 sabit raster SHA-256 × 1/2/4/8 worker**, debug ve release geçti.
Bu 40 raster her profilde aynı frozen 10 hash'e karşı sınanır; beklenen
hash hesaplanmaz, fixture'dan okunur. Platform matematik farkı çıkarsa test
hata verir; golden'ı güncelleyen bir fallback yoktur.

Kaynak beş Rust testi taşındı. banded_raster_is_bit_identical_to_the_single_pass:
40×40 aynı altı ondalık input, altı render mode, 211×157;
tek geçişe karşı 2/3/7/16/157/400 band, RGBA tam eşit ve f32 depth to_bits eşit.

On bir integration testi INVENTORY'deki saf beklentileri gruplar:
retained/fresh packet (generation hariç), RGBA/centroid pick; dört surface
mode × ratio 1/2 × dört camera/size/material geçişi; üç series mode,
gap/alpha/width/shape; invalid material sonrası cache/topoloji; descending
numeric/log interpolation; beş analytic marker coverage ve subpixel;
depth tie/source identity, 1e12+.25 precision, camera cache/atomic failure,
perspective, log gap, surface barycentric pick/clip, 4096 screen/5000 full
vector export; saved-view unknown alan; stroke dash/pattern/marker area;
48 raster budget ve 16 invalid dimension vakası. GPU raw f64, id/gap,
exact topology, CPU shared color, yedi mode/exact length/raw alignment,
unsupported material, 100001 tam kaynak indeksi ve atomic GPU camera sınanır.
80×75 kaynak GPU recipe'si metadata string+binary olarak 1/2/4/8 eşittir.

## Oracle yöntemi ve sınırı

`tools/equivalence` ayrı Cargo projesidir. Hash-pinned orijinal sahnenin
6–1448 satırları ve GPU'nun 1–68 satırları CarbonPlot altında derlenir;
PyO3 import/anotasyon/token/detach ve Python sonuç sarmalama sınırları saf
String/Vec sınırına çevrilir. Orijinal hesap gövdeleri, global parallel çağrısı,
worker_count()*2, band eşiği, indexed collect ve sıralama aynıdır.
Harness dış bounded havuzda çalışır; orijinal install shim'i bu havuzdaki
closure'ı çalıştırır ve worker_count gerçek Rayon worker sayısını okur.
Orijinal axes daha önce hash/gövde kontrolü yapılan kaynak kopyasına bağlıdır.
Production API gerçek carbonplot-core dependency'sinden çağrılır.

Xorshift64 seed 0x434152424f4e3c01: 32 sahne; ilk 80×80 matris paralel
eşiği aşar, diğerleri 3..12 grid veya gap içeren iki seri; büyük origin,
descending/log Z surface, log X invalid sample ve source index boşluğu dahil.
Yedi mode, değişen smooth/grid/palette/grid_config; orthographic/perspective,
pan/equal_scale/yaw/pitch; ikinci CPU materyali dash/pattern/triangle içerir.
Frame/statistics/camera/navigation JSON string'leri tam byte, sayılar ayrıca
recursive f64 to_bits ile; RGBA ve GPU payload tam byte karşılaştırılır.
Pick her worker'da ilk sekiz sample/radius 0 ve 10, triangle centroid için
orijinalle karşılaştırılır. Materyal/kamera/input hatalarının tam metni eşittir.
Frame JSON, RGBA ve GPU metadata+binary ayrıca worker baseline'ıyla eşittir.
Etiket invalidation, navigation komutları, saved view ve raster plan da sınanır.
Bu sayılar vaka gruplarıdır; tekil float/byte sayısı değildir.

Tam PyO3 extension derlenmedi: core'a alınmayacak Python/NumPy/Qt host
bağımlılıkları içerir. Derlenemeyen saf kernel yoktur; alternatif kanıt
hash/body denetimi + standalone orijinal saf kernel + frozen rasterdır.
Qt painter/font/export, Python exception sınıfı/GIL/transport, GPU viewer ve
fallback, Layout/facade entegrasyonu ve UI persistence çalıştırılmadı.
Core #![forbid(unsafe_code)] korundu. Desktop/pencere oluşturulmadı.
Datenburg altında dosya oluşturma/değiştirme/silme, build/test/GUI veya
Python host import'u yapılmadı. Açık işler: PyO3/Qt/facade adaptörleri,
önceden açık birim kataloğu/paket-lisans sahipliği ve Workbook paketlemesi.
