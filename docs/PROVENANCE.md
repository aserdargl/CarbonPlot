# Kaynak izi — 14 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

## Aşama 3c-1 kopya aralıkları ve uyarlamalar

Kaynak kök `D:/MySoftware/Datenburg/rust/datenburg_accel/src/`; satırlar
1 tabanlı ve uçlar dahildir. Hash tam dosyanın ham byte SHA-256'sıdır.

| Kaynak | Satırlar | Tam kaynak SHA-256 | Hedef |
|---|---|---|---|
| carbon_plot_3d.rs | 6–296 | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` | scene3d/mod.rs: tipler, kamera, validate_view/raster_plan, matematik |
| carbon_plot_3d.rs | 297–805 | aynı | scene3d/topology.rs: from_json, retained geometri, malzeme, projection/prepare |
| carbon_plot_3d.rs | 806–1180 | aynı | scene3d/raster.rs: sıralı/bandlı CPU depth raster |
| carbon_plot_3d.rs | 1181–1448 | aynı | scene3d/api.rs: saf API, navigation, frame/raster/pick/statistics |
| carbon_plot_3d.rs | 1449–1532 | aynı | scene3d/mod.rs: beş kaynak Rust testi, single-pass/banded depth bit parity dahil |
| carbon_plot_gpu3d.rs | 1–68 | `7efa13f0aea8bb488290ed8df603f2c08d342a1f5bf15fe72c06f82328d9abcc` | src/gpu3d.rs; scene3d alt modülü, crate kökünden re-export |

Tüm hedefler `crates/carbonplot-core/` altındadır. Her dilim yol/satır/hash
yorumuyla taşınır. `tools/equivalence/extract_stage3c1.py --check` kaynak
hash'lerini ve rustfmt sonrası tüm production/oracle kopyalarını doğrular.

Sınır uyarlamaları: CarbonPlotScene3D → Scene3D; PyO3 import/anotasyon,
Python token ve detach kalkar; PyResult/PyValueError → Result<_, String>/String.
String'e identity dönüşüm kaldırılır. raster_frame PyBytes yerine cache
RGBA'sının Vec<u8> kopyasını, GPU payload PyRef yerine &Scene3D alıp
metadata+Vec<u8> döndürür. GPU encode gövdesi aynıdır. Public saf girişlerin
ve kardeş modül raster helper'larının görünürlüğü açılır. Kaynak sonundaki
#[path] core gpu3d.rs'ye yönelir. axes modül adı core adına çevrilir.

Production Scene3D'ye Executor alanı/with_executor constructor eklenir;
from_json Aşama 2 bounded available-workers havuzunu kurar. Orijinal
parallel::worker_count/install çağrıları bu handle'a gider; raster_into aynı
handle'ı parametre alır. Band sayısı/eşiği ve indexed collect/zip/for_each
sırası korunur. Oracle bu değişiklikleri almaz: tek modülde orijinal global
parallel çağrıları kalır; harness dış havuzda aynı worker sayısını verir.
Oracle axes mevcut hash-pinned orijinal axes kopyasına bağlıdır.
Production ve oracle için yalnız kaynak ifadelerini koruyan Clippy istisnaları
collapsible_if/manual_range_contains/needless_range_loop/field_reassign_with_default;
ok_expect kaynak testinden gelir. Matematik/validasyon/kontrol sırası değişmez.

Python testleri import edilmez; saf beklentiler tests/stage3c1.rs'ye çevrilir.
Hash'ler extraction aracı tarafından ayrıca doğrulanır:

| D:/MySoftware/Datenburg/tests/ kaynağı | Saf recipe satırları | SHA-256 |
|---|---|---|
| test_carbon_plot_3d_raster_golden.py | 16–28 | `f38d0865ef387c7775ec08806dabb9c00f59c19e6e6ef164dea2573de4d87981` |
| test_carbon_plot_3d_retention.py | 10–103 | `d98433c2fbc557e1007271f5eb402323d0b2ae61ad784e039a47ae6dbbfc2279` |
| test_carbon_gpu3d_payload.py | 16–102 | `e71667038aed336690d54569d82936f29878dbd8901385db2a73a8fe127deba4` |
| test_carbon_plot_3d.py | 16–156 | `7ec4cd00931fcd1b83bcc14abf1ceee193415b34d0881af006c55f68282fb181` |
| test_carbon_plot_stability.py | 75–92, 110–116 | `b37ef79b63cde5a7e2c2ec038569d37be0e24194494183dbc1694c154841ab4d` |

Satırlar saf recipe dayanağıdır; pytest/Qt/NumPy wrapper'ları taşınmaz.
Golden girdisinde Python math işlemlerinin sırası Rust'a aynen çevrilir;
fixture/içindeki hash'ler değişmez ve yeniden üretilmez. SHA-256 sha2 yalnız
dev-dependency'dir. Tam Python extension/Qt host yerine hash-pinned saf
oracle derlenir; çalıştırma kanıtı STAGE3C1_VALIDATION.md'dedir.

## Aşama 3b kopya aralıkları ve uyarlamalar

Satırlar uçlar dahil, 1 tabanlıdır. Kaynak kök
`D:/MySoftware/Datenburg/rust/datenburg_accel/src/`. Her kopya dilimi kaynak
yolu/satır aralığı/tam dosya SHA-256 yorumu taşır. Araç:
`python tools/equivalence/extract_stage3b.py --check`.

| Kaynak | Dilimler | Tam kaynak SHA-256 | Hedef |
|---|---|---|---|
| carbon_plot.rs | 3–875; 876–1702; 1703–1720; 1721–1923 | `c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2` | core analysis.rs; tools/equivalence/src/stage3b_original_analysis.rs |
| carbon_plot_axes.rs | 1–101; 102–663; 664–927; 928–1417; test 1418–1633 | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` | core axes.rs; stage3b_original_axes.rs (test modülleri oracle'a alınmaz) |
| carbon_plot_main.rs | 1–223; 224–533; 534–765; 766–954 | `46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf` | core main_plot.rs; stage3b_original_main.rs |
| graphcalc_worksheet/units.rs | 7–773 | `03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68` | yalnız tools/equivalence/src/stage3b_original_units.rs; orijinal sıcaklık fonksiyonu ve bağımlılık kapanımı; core'a katalog girmez |

Production sınır uyarlamaları:

- Analysis: PyO3 import/anotasyonları dışarıda; iki JSON girişinin PyResult/
  PyValueError sınırı crate::Result/Error::Analysis olur. Parse/hata prefix'i,
  analyze_matrix ve serialization gövdeleri aynıdır. range_text ve
  parse_clipboard_text public olur. Altı kaynak test gövdesi aynıdır.
- Axes: pub(crate) yüzeyleri pub; compute_axis_plan private String kernel'i
  ve public Result<_,Error> sınırı. Kernel/build_top_x_axis UnitResolver alır.
  İki katalog çağrısı temperature_affine().map(scale,offset) olur; hata metni
  Display ile unit_error'a taşınır. Celsius fallback tuple'ı aynıdır. Dokuz
  kaynak testine yalnız test resolver argümanı eklenir. TestUnits yeni yazılmış,
  test-only sınırlı hosttur; production bağımlılığı/kataloğu değildir.
- Main: accurate_numeric→numeric, plot_distribution→distribution; dağılım
  Error'ı private kernel'de eski String'e çevrilir. Public prepare,
  prepare_render, rename_series private String gövdelerine delege eden
  Result<_,Error> sınırı kazanır. Diğer görünürlükler pub olur.
- Analysis collapsible_if ve axes manual_range_contains Clippy istisnaları
  kaynak ifadeleri korur; başka matematik/kontrol akışı değişmez. Rustfmt uygulanır.

Oracle analysis de yalnız PyO3 taşıma sınırını String'e indirger; hata prefix'i
ve serde çağrıları aynıdır. Axes/main oracle hesapları birim/numerik/distribution
orijinal modüllerini çağırır. Orijinal Python extension derlenmez; saf kaynak
kapanımı CarbonPlot tools projesinde derlenir. Production raw probe kopyaları
`stage3b_production_{analysis,main}.rs` gerçek core dosyalarının aynı extraction
sonucu + salt-okuma probe fonksiyonlarıdır; --check bunları da yeniden doğrular.
Probe'lar yeni harness kodudur; kaynakta veya public core API'de yoktur.
Public API karşılaştırmaları ayrıca gerçek crate dependency'sinden yapılır.

Uyarlanan Python beklentileri (kopya kod değil, Rust'a çevrilen assertions):

| Mutlak kaynak yolu | Satırlar | SHA-256 |
|---|---|---|
| D:/MySoftware/Datenburg/tests/test_carbon_plot_all_types.py | 94–159; 189–223; 241–251; 352–366 | `f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13` |
| D:/MySoftware/Datenburg/tests/test_carbon_plot_axes_scales.py | 37–235 saf plan assertions; Qt/widget/export ayrılır | `1f6de7eb476f68f7724b6986cbba58c6297586dd6daba60928e94d1f4563812d` |

Hedef `crates/carbonplot-core/tests/stage3b.rs`. Histogram literal count/edge
beklentileri kaynak NumPy çağrısı ile CarbonPlot kökünden hesaplanıp kontrol
edildi; frozen fixture değildir. Rust testleri kaynak toleranslarını korur.
RNG yeni xorshift64 girdileriyle iki Rust implementasyonunu karşılaştırır;
Python'un RNG'sini yeniden ürettiği iddia edilmez. Datenburg'da yazma/build/test/
GUI veya host modülü import'u yapılmadı. Golden değişmedi.

SHA-256 dosyanın ham byte dizisine aittir. Kaynaklar yalnız okundu; Datenburg altında uygulama, build veya test çalıştırılmadı. CarbonPlot doğrulaması STAGE2_VALIDATION.md, STAGE3A_VALIDATION.md ve STAGE3B_VALIDATION.md içindedir.
Fixture yeniden üretilmedi. Aşağıdaki kaynak hash’leri sözleşmenin statik dayanaklarıdır; Aşama 2 kopyaları ayrıca belirtilir, diğer dosyalar statik referanstır.

| Kaynak (mutlak yol) | SHA-256 | CarbonPlot kopyası |
|---|---|---|
| `D:/MySoftware/Datenburg/tests/data/carbon_plot_3d_raster_golden.json` | `4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943` | `fixtures/carbon_plot_3d_raster_golden.json` (kaynakla byte eşit) |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/lib.rs` | `ff0225da4ff5dbfa13416634287194193a3dadd6aba5a1167ad11152b8ddf2f2` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/metadata.rs` | `d010ec85084b69a11c771c0f0d201101e091d381dd06c1d4a1bb9b02b5401c9d` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot.rs` | `c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2` | core analysis.rs ve stage3b oracle; 3?1923, s?n?r ayr?m? a?a??da |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_axes.rs` | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` | core axes.rs ve stage3b oracle; 1?1633 |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_coordinates.rs` | `2f8cd6847e47904caae98bcf4f781b042e038797a885c3797b46b77ecf206ebe` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_labels.rs` | `283a777d3106a3f912d000e08beae04c4684d69bf2aac3cf74377800d1be1e6f` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_main.rs` | `46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf` | core main_plot.rs ve stage3b oracle; 1?954 |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs` | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_picking.rs` | `b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_navigation.rs` | `a2aa95e855187f290d0a5f16aaeab868bf1ca120f2c9f917e06690ce3f3a2c72` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_navigation_tests.rs` | `c39564937cb49131e4ac616ec637461036576b840058317ce18bae50d953dbf9` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs` | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_gpu3d.rs` | `7efa13f0aea8bb488290ed8df603f2c08d342a1f5bf15fe72c06f82328d9abcc` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs` | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs` | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs` | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_transport.rs` | `d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/accurate_numeric.rs` | `95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812` | core numeric.rs ve equivalence original_numeric.rs; 8–64 |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/plot_distribution.rs` | `219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3` | core distribution.rs ve equivalence original_distribution.rs; 5–203; testler aşağıda |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/plot_publication_profile.rs` | `e48c71e3c0866239bb73eda1ddf2fa73b218bd4bfb9814ce0fa56bdbf41b66cb` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/parallel.rs` | `dc7196b2dc066cd5521120362b2761265db448dcae4e45fbc239368c2e01b5d3` | Yok; statik referans |
| `D:/MySoftware/Datenburg/rust/datenburg_accel/src/graphcalc_worksheet/units.rs` | `03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_picking.py` | `1e21587b828c9f50ed2bde9a18545c2136abdbd8c496a34fa39596220cc67c37` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_3d_retention.py` | `d98433c2fbc557e1007271f5eb402323d0b2ae61ad784e039a47ae6dbbfc2279` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_gpu3d_payload.py` | `e71667038aed336690d54569d82936f29878dbd8901385db2a73a8fe127deba4` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_3d_raster_golden.py` | `f38d0865ef387c7775ec08806dabb9c00f59c19e6e6ef164dea2573de4d87981` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_heatmap_native_colors.py` | `077ca8a39c4667344cfaeba644a9dbee97967f44b81ac0fad7818a5c25932f85` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_heatmap_index.py` | `3c4aba466f03ca3be64e72ebbe0b002b0427c61dd95b275aca0daf4c08c164a1` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_all_types.py` | `f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_science.py` | `1c76b399bb1ca45a6662c7140fafc870f80ca32508fbbbb8874f87b7b9f9c0f5` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_overlays.py` | `cafa73ee15f80516573e169cfea7e947854ccb1aab5a64043cb5dfbb9cf82e4e` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_stability.py` | `b37ef79b63cde5a7e2c2ec038569d37be0e24194494183dbc1694c154841ab4d` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_3d.py` | `7ec4cd00931fcd1b83bcc14abf1ceee193415b34d0881af006c55f68282fb181` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_native_transport.py` | `ffded4761119ef3deb94a275462547faa03ba3bb4fee2fad91f948910fd3a522` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_render_parity.py` | `50cd51d54081d9235f4e597f6cb993260d09eb5babf227547930ce4c3fdedef3` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_plot_dense_markers.py` | `72699941714c8c6b52b58f01f37b31a9b68fa0ec7e6ff4b8e539494fb654d659` | Yok; statik referans |
| `D:/MySoftware/Datenburg/tests/test_carbon_standalone_navigation.py` | `3f23c2b15915d87e232d60d938a981f7f7a6481e4d1237a19721395da1898540` | Yok; statik referans |
| `D:/MySoftware/Datenburg/native/rust_acceleration_contract.py` | `870a94e3b8b474adec26a567513f717ddf16e71b5427910e2822fe59289fef19` | Yok; statik referans |

## Aşama 2 kopya aralıkları ve uyarlamalar

Kaynak kök `D:/MySoftware/Datenburg/rust/datenburg_accel/src/`.
Satırlar 1 tabanlı ve uçlar dahildir. Hash dosyanın tamamının ham byte SHA-256'sıdır; gövdeler kaynak satırlarıyla metin eşitliğinde kopyalandı (dosya satır sonları LF).

| Kaynak | Satırlar | Tam kaynak SHA-256 | Hedef / işlem |
|---|---|---|---|
| accurate_numeric.rs | 8–64 | `95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812` | crates/carbonplot-core/src/numeric.rs ve tools/equivalence/src/original_numeric.rs; üç fonksiyonun gövdeleri birebir |
| accurate_numeric.rs | 286–307 | `95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812` | numeric.rs source_tests: finite_scale_and_cancellation testinin mean/lerp beklentileri; kapsam dışı trapezoid beklentileri ve decimal_locale_and_ambiguity testi alınmadı |
| plot_distribution.rs | 5–203 | `219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3` | crates/carbonplot-core/src/distribution.rs: sabitler, Distribution, percentile, statistics, segment, box/violin/KDE, geometry_json; tools/equivalence/src/original_distribution.rs bu aralığın birebir kopyası |
| plot_distribution.rs | 246–271 | `219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3` | distribution.rs içindeki iki kaynak testi ve test modülü birebir |

Production distribution sınır farkları: iki `pub(crate)` → `pub`; geometry_json dönüşü `Result<serde_json::Value, String>` → `Result<serde_json::Value, crate::Error>`. Gövdedeki mevcut `map_err(str::to_string)?` korunur; Error::from(String) metni Distribution varyantına taşır. Oracle'da bu değişiklikler yoktur. Diğer hesap metninde fark yoktur.

units.rs, executor.rs, error.rs yeni sınır kodudur; Datenburg kaynağı kopyası değildir. parallel.rs yalnız tasarım referansı olarak okundu. Ek edge testleri ve karşılaştırma probe/RNG kodu yeni yazıldı. Kaynak/fixture hash ve dilim doğrulaması: `python tools/equivalence/verify_sources.py`.

## Aşama 3a kopya aralıkları ve uyarlamalar

Kaynak kök yine `D:/MySoftware/Datenburg/rust/datenburg_accel/src/`.
Hash tam dosyanın ham byte SHA-256'sıdır; satırlar 1 tabanlı, uçlar dahildir.
Yukarıdaki tarihsel “Yok; statik referans” kayıtlarından aşağıdaki altı dosya
artık bu aralıklarla kopyalanmıştır. Her kopya kendi kaynak yol/satır/hash yorumunu
taşır. Gövdeler rustfmt dışında korunur; açık sınır farkları aşağıdadır.

| Kaynak | Satırlar | Tam kaynak SHA-256 | Hedef |
|---|---|---|---|
| carbon_plot_coordinates.rs | 1–142 (testler dahil) | `2f8cd6847e47904caae98bcf4f781b042e038797a885c3797b46b77ecf206ebe` | core coordinates.rs; equivalence stage3a_original_coordinates.rs |
| carbon_plot_labels.rs | 1–117 (testler dahil) | `283a777d3106a3f912d000e08beae04c4684d69bf2aac3cf74377800d1be1e6f` | core labels.rs; equivalence stage3a_original_labels.rs |
| carbon_plot_picking.rs | 1–159 | `b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d` | core picking.rs; equivalence stage3a_original_picking.rs |
| carbon_plot_navigation.rs | 6–23; 25–29 wrapper sınırı | `a2aa95e855187f290d0a5f16aaeab868bf1ca120f2c9f917e06690ce3f3a2c72` | core navigation.rs; oracle yalnız box_bounds |
| carbon_plot_navigation_tests.rs | 1–40 | `c39564937cb49131e4ac616ec637461036576b840058317ce18bae50d953dbf9` | navigation.rs ve oracle içindeki test modülü |
| carbon_plot_paint.rs | 4–30, 45–80, 184–189, 205–252, 253–279, 294–445 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` | core paint.rs; equivalence stage3a_original_paint.rs; stamp testi dahil |

Uyarlamalar: pub(crate)→pub; picking import'u crate::paint; navigation import'u
crate::coordinates. Projection::validate ve box_bounds hata tipi String→Error;
iki eski validasyon metni Error::Coordinates içine konur. Box-zoom PyO3
wrapper'ı saf Result girişine çevrildi, serde hata prefix'i değişmedi.
Heatmap #[pyfunction] ve Python/detach wrapper alınmadı; heatmap_colors kernel'i
public yapıldı (oracle'da yalnız pub(crate) görünürlük probu).

Paint clipping için yalnız isim/dönüş sınırı değişti: typed_path çağrısı yerine
points.to_vec(), encode_path çağrısı yerine visible döner. encode_path'in saf
253–279 prefix'i path_elements adını ve `(elements,last_move)` dönüşünü alır;
280–292 byte encoder alınmadı. marker_picture/tiles/path byte girişleri alınmadı.
Paint'in kaynak gövdelerini/sırasını koruyan yerel lint istisnaları:
type_complexity, too_many_arguments, manual_is_multiple_of, needless_range_loop,
identity_op, items_after_test_module. Sayısal ifade veya kontrol akışı değişmedi.

`extract_stage3a.py --check` altı kaynak hash'ini, tüm oracle ve production
kopyalarını belirtilen değişikliklerle rustfmt sonrası birebir doğrular.
Oracle tamamen kaynak PyO3 modülünü derlemek yerine saf dilimleri CarbonPlot'ta
derler. Navigation wrapper hata oracle'ı aynı serde parse/prefix tarifini
kullanır. Test recipes için yukarıdaki picking/overlays/heatmap Python hash'leri
geçerlidir; Rust integration beklentileri ve seed/probe kodu yeni yazılmıştır.
NumPy giriş üreticisi kaynak picking tarifini ve draw sırasını korur; Datenburg
Python modüllerini import etmez. Frozen fixture hash/byte kontrolü önceki araçta
korundu. Güncel çalıştırma kanıtı: [STAGE3A_VALIDATION.md](STAGE3A_VALIDATION.md).

## Aşama 3c-2 kopya aralıkları ve uyarlamalar

Kaynak: `D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs`.
Tam dosyanın ham SHA-256'sı:
`3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe`.
Satırlar 1 tabanlı, uçlar dahildir. Yukarıdaki statik kayıt bu aktarım için
artık aşağıdaki dilimlerle tamamlanır.

| Satırlar | Hedef / içerik |
|---|---|
| 13–110 | `science/mod.rs`: import, compensated toplam, Student-t, sayı/denklem metni |
| 111–607 | `science/groups.rs`: tekrar adları, PCHIP, owned örnekler, SD/SE/CI95 ve bandlar |
| 608–1450 | `science/fits.rs`: doğrusal/polinom/nonlinear yedi fit ve fit notları |
| 1451–2289 | `science/field.rs`: grid, eksik hücre doldurma, bicubic, marching squares/stitching, contour/surface planı |
| 2290–2374 | `science/mod.rs`: public compute_science_plan |
| 2375–2575 | `science/mod.rs`: beş kaynak Rust testi |
| 13–2374 | `tools/equivalence/src/stage3c2_original.rs`: hesap gövdeleri ve özgün katalog çağrısı |

Uyarlamalar yalnız sınır/görünürlük/import düzeyindedir: accurate_numeric →
numeric; sibling modüllerin okuduğu RawPoint/RawSeries alanları ve girişleri
pub(super); public compute_science_plan artık `(request, &dyn UnitResolver)`
alır ve `crate::Result<Value>` döndürür. Kaynak girişin Err dalı yoktur;
fit hataları eskisi gibi JSON fit_notes içindedir, yeni fatal hata eklenmez.
Arrhenius ve fit dispatch UnitResolver'ı iletir; katalogdan gelen affine'nin
scale/offset'i okunur, `slope_k * x + offset_k` işlem sırası korunur.
Host Error Display metni özgün katalog mesajı olmalıdır; oracle hostu özgün
units.rs fonksiyonuna delege eder. Üretim core'una katalog kopyalanmaz.

Testlerde yalnız resolver parametresi için yerel wrapper eklenir;
`science/test_units.rs` yalnız cfg(test)/integration hostudur. Kaynak döngü
ve ifadelerini korumak için manual_range_contains, needless_range_loop,
type_complexity yerel Clippy istisnaları kullanılır; aritmetik değiştirilmez.
`extract_stage3c2.py --check` her production/oracle dosyasını rustfmt sonrası
beklenen dilimlerle tam karşılaştırır. Raw observer'ın iki tarafta aynı
kopyası eklenir; production probe modüller birleştirilerek türetilir, gerçek
core public API'si ayrıca karşılaştırılır.

Yeni integration beklentileri `D:/MySoftware/Datenburg/tests/test_carbon_plot_science.py:50–289`
kaynağından çevrildi; SHA-256:
`1c76b399bb1ca45a6662c7140fafc870f80ca32508fbbbb8874f87b7b9f9c0f5`.
`test_carbon_plot_all_types.py` SHA-256:
`f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13`;
SD/large-origin fit/gap/error/band/zero-span saf beklentileri zaten stage3b.rs
portunda bulunur ve bu aşamada yeniden geçti. Bu dosyalar salt okunur hash
kontrolüne dahildir. Frozen fixture değişmez; yeni frozen fixture üretilmedi.
Kanıt: [STAGE3C2_VALIDATION.md](STAGE3C2_VALIDATION.md).

## Aşama 3d kaynak dilimleri ve sınır uyarlamaları

Kaynak kök `D:/MySoftware/Datenburg/rust/datenburg_accel/src/`.
Satırlar 1 tabanlı, iki uç dahildir. Ham dosya SHA-256:

| Dosya | SHA-256 |
|---|---|
| carbon_plot_layout.rs | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| carbon_plot_workbook.rs | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` |
| carbon_plot_transport.rs | `d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037` |

| Kaynak/dilim | Hedef |
|---|---|
| layout 3–836 | layout/model.rs: binding/recipe/annotation/panel/grid/document ve assignment kernel |
| layout 863–894 | presentation.rs: publication ve diğer nötr tema fallback; sidebar 853–862 alınmadı |
| layout 895–915,1652–1812 | layout/mod.rs: workspace snapshot, domain public API; Py alanları constructor'dan çıkarıldı |
| layout 918–951,1085–1144,1268–1651 | layout/policy.rs: 3D/coordinate, screen key/grid, main JSON, legend/Plot Edit, axes/science |
| layout 954–1012 | layout/style.rs: native style dalı; from/to_python/attach_points ve digest temizleme hosta ayrıldı |
| layout 1015–1073,1147–1266 | layout/retained.rs: uyarlanmış owned request/result/generation/path/pick/marker/stamp/label sınırları |
| layout 1814–2083 | layout/tests.rs: 11 kaynak testi |
| workbook 3–309 | workbook/model.rs: sheet/history/action/document |
| workbook 316–431 | workbook/ranges.rs: range/draft marker politikası |
| workbook 311–314,453–507,509–648 | workbook/mod.rs: public API + 3 kaynak testi; yerel menu yerine command/enabled |
| transport 14–38 | layout/points.rs: OwnedPoints veri/from_entry ve point metadata JSON; get için güvenli Option sınırı |
| layout/workbook aynı saf dilimler | tools/equivalence/src/stage3d_original_{layout,workbook}.rs |
| layout 852–894 | stage3d_original_presentation.rs: tam eski profil; production sidebar dalını almaz |

`extract_stage3d.py --check` kaynak hash'lerini ve source-derived production/
oracle dilimlerini rustfmt sonrası yeniden karşılaştırır. PyResult yerine
Result<T,String>, PyValueError::new_err yerine string `message` sınırı;
crate import adları core modüllerine çevrilir. Kaynak analiz girişi artık saf
analysis::carbon_plot_analyze_json'dur; bağımlı hesaplar kopyalanmaz.
Axes/science UnitResolver parametresi alır. Python cache digest/counter ve
Py nesneleri hostta kalır. SHA-256 screen key hesabı korunur.
Retained.rs yeni owned sınır uyarlamasıdır; tüm dosyası birebir kaynak gövdesi
iddiası yoktur. Testler core prepare_render/path/pick/marker sonuçlarıyla
karşılaştırır; Python cache/transport/Qt codec parity iddiası yoktur.
OwnedPoints from_entry gövdesi extraction denetimindedir; get metadata eski
point alanlarıdır, Python slice/IndexError yüzeyi core'a alınmaz.

Native Python beklentileri `D:/MySoftware/Datenburg/tests/` kaynaklarından
Rust'a çevrildi; frozen veri üretilmedi. Dosya/hash:

| test_carbon_plot_*.py | SHA-256 |
|---|---|
| assignment_menu | `35a72a83663a52b93ff7d8db3ca330bdcc647ba68c3067db44d11055d1938aa7` |
| multiplot | `b98ad56b4901cef2a2bf85cd64c3714ad0348394ee03fb22ffa35d971a71112a` |
| range_highlights | `cd74c4f0988a3fc0e540aae515d7d0153a97a767374fd9774ee2f2a8e279f737` |
| series_management | `8560c1f4da610abcfa860975f808182fb9795f0a28a793971039169b72956fbc` |
| shared_horizontal | `794c43adeab5f7bb509ba9866d424e28b08e841fcc5eada84bd2f00b6c9723d3` |
| sheet_tabs | `798c1619ddb4194b005264ed5c068c526252d6d67b6f5071bfea664abada45f2` |

Kaynak aralıkları: assignment_menu 125–161; multiplot 93–121,195–222,
348–360,398–423; range_highlights 30–44,71–111; series_management 53–69;
shared_horizontal 43–161; sheet_tabs 36–95,158–170. Kaynak widget/assert
bölümlerinin tümü taşınmış değildir: ayrım INVENTORY ve STAGE3D_VALIDATION'da.

## Aşama 4b — Qt byte codec ve Python metotları

Kaynak kök `D:/MySoftware/Datenburg/`; tüm aralıklar 1 tabanlı ve iki uç dahil.
`tools/equivalence/extract_stage4b.py --check` aşağıdaki altı hash'i salt okunur
doğrular, üretim codec ve bağımsız orijinal oracle'ı rustfmt sonrası denetler.

| Kaynak | Ham dosya SHA-256 |
|---|---|
| rust/datenburg_accel/src/carbon_plot_paint.rs | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| rust/datenburg_accel/src/carbon_plot_layout.rs | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| tests/test_carbon_plot_native_transport.py | `ffded4761119ef3deb94a275462547faa03ba3bb4fee2fad91f948910fd3a522` |
| tests/test_carbon_plot_dense_markers.py | `72699941714c8c6b52b58f01f37b31a9b68fa0ec7e6ff4b8e539494fb654d659` |
| tests/test_carbon_plot_render_parity.py | `50cd51d54081d9235f4e597f6cb993260d09eb5babf227547930ce4c3fdedef3` |
| plot/plot_carbon_canvas.py | `243678c25fe73fbe22354c0a3f6261d34e123afd3bfde42fe2178a4797a7dc9e` |

| Kaynak dilimi | Hedef ve uyarlama |
|---|---|
| paint 82–157 | codec/lib.rs `marker_picture`; yalnız pub(crate) → pub ve rustfmt |
| paint 158–183 | codec/lib.rs `tiles`; mapping core'dan, typed_path codec'ten; hesap gövdesi aynı |
| paint 190–204 | codec/lib.rs `path`/`typed_path`; yalnız görünürlük değişir |
| paint 205–252 | codec `clipped_typed_path`, mevcut core `clipped_points` çıktısını encode eder; hesap tekrar kopyalanmaz |
| paint 253–279 | codec `encode_path`, mevcut core `path_elements` çıktısını alır; hesap tekrar kopyalanmaz |
| paint 280–292 | codec `encode_elements`; elemanlar borrowed slice olduğundan `in &elements` → `in elements`; alan sırası/bit/endianness korunur |
| paint 82–292 | crates/carbonplot-qt-codec/tests/support/stage4b_original.rs; bağımsız orijinal mapping/clipping/encoding/marker/tile gövdeleri, yalnız import ve rustfmt |
| layout 1074–1079,1146–1173,1194–1201 | py/layout.rs üç yeni metot; private alanlar yerine mevcut owned core accessor'ları, PyBytes ve detach sınırı aynı |
| native_transport 184–211,282–287,321–326 | tests_py/test_qt_codec.py Qt byte decode/pick, nonmonotonic full path, unknown picture/source preservation |
| dense_markers 46–89 | native threshold/full marker/stamp beklentileri; sprite Qt image yerine bir premultiplied pixel; million native çıktı kontrolü, süre kapısı alınmadı |
| render_parity 15–29,49–53,129–139,234–256 | native full-source/pick, dense tile/geometri, fractional NumPy default_rng(92) ve QPIC taşıma; pixel/widget replay alınmadı |
| plot_carbon_canvas 2024–2061 | tests_py/qt_helpers.py dört shape template primitive'i; sabit center=0/radius=2.5, GUI/host sınıfı import edilmez; QPicture(23) açık format |

Dosya içi kaynak yolu/aralık/hash yorumları korunur. Codec integration testinin
oracle dosyası tools/equivalence altından derlenir; sabit tohumlu karşılaştırma
ayrıca `stage4b` binary'siyle debug/release çalıştırılabilir. Kaynak paint'in
tek stamp unit testi core'da zaten taşınmıştır, değiştirilmemiştir.
Yeni Python byte probe/harness'ı test girdileri üretir; orijinal host test
dosyalarını import etmez. Kanıt ve kalan sınırlar: [STAGE4B_VALIDATION.md](STAGE4B_VALIDATION.md).

## Dosya başına kaynak dizini

Bu dizin, daha önce Rust dosyalarının içinde duran kaynak yorumlarının yerini alır.
Sıra, dilimlerin dosyadaki sırasıdır. Yollar Datenburg deposunun köküne göredir;
hash, taşıma anındaki tam kaynak dosyasının SHA-256 değeridir. Taşımadan sonra
eklenen kod dizinde yer almaz. `presentation.rs` dosyasının hash'i yayınlanan
wheel manifestine girdiği için kendi kaynak yorumunu korur.

| Dosya | Kaynak | Satırlar | SHA-256 |
|---|---|---|---|
| crates/carbonplot-core/src/analysis.rs | rust/datenburg_accel/src/carbon_plot.rs | 3-875 | `c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2` |
| crates/carbonplot-core/src/analysis.rs | rust/datenburg_accel/src/carbon_plot.rs | 876-1702 | `c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2` |
| crates/carbonplot-core/src/analysis.rs | rust/datenburg_accel/src/carbon_plot.rs | 1703-1720 | `c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2` |
| crates/carbonplot-core/src/analysis.rs | rust/datenburg_accel/src/carbon_plot.rs | 1721-1923 | `c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2` |
| crates/carbonplot-core/src/axes.rs | rust/datenburg_accel/src/carbon_plot_axes.rs | 1-101 | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` |
| crates/carbonplot-core/src/axes.rs | rust/datenburg_accel/src/carbon_plot_axes.rs | 102-663 | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` |
| crates/carbonplot-core/src/axes.rs | rust/datenburg_accel/src/carbon_plot_axes.rs | 664-927 | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` |
| crates/carbonplot-core/src/axes.rs | rust/datenburg_accel/src/carbon_plot_axes.rs | 928-1417 | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` |
| crates/carbonplot-core/src/axes.rs | rust/datenburg_accel/src/carbon_plot_axes.rs | 1418-1633 | `fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6` |
| crates/carbonplot-core/src/coordinates.rs | rust/datenburg_accel/src/carbon_plot_coordinates.rs | 1-142 | `2f8cd6847e47904caae98bcf4f781b042e038797a885c3797b46b77ecf206ebe` |
| crates/carbonplot-core/src/distribution.rs | rust/datenburg_accel/src/plot_distribution.rs | 5-203 | `219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3` |
| crates/carbonplot-core/src/distribution.rs | rust/datenburg_accel/src/plot_distribution.rs | 246-271 | `219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3` |
| crates/carbonplot-core/src/gpu3d.rs | rust/datenburg_accel/src/carbon_plot_gpu3d.rs | 1-68 | `7efa13f0aea8bb488290ed8df603f2c08d342a1f5bf15fe72c06f82328d9abcc` |
| crates/carbonplot-core/src/labels.rs | rust/datenburg_accel/src/carbon_plot_labels.rs | 1-117 | `283a777d3106a3f912d000e08beae04c4684d69bf2aac3cf74377800d1be1e6f` |
| crates/carbonplot-core/src/layout/mod.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 895-915 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/mod.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 1652-1812 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/model.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 3-836 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/points.rs | rust/datenburg_accel/src/carbon_plot_transport.rs | 14-32 | `d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037` |
| crates/carbonplot-core/src/layout/policy.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 918-951 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/policy.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 1085-1144 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/policy.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 1268-1651 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/retained.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 1015-1073,1147-1266 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/style.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 954-1012 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/layout/tests.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 1814-2083 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-core/src/main_plot.rs | rust/datenburg_accel/src/carbon_plot_main.rs | 1-223 | `46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf` |
| crates/carbonplot-core/src/main_plot.rs | rust/datenburg_accel/src/carbon_plot_main.rs | 224-533 | `46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf` |
| crates/carbonplot-core/src/main_plot.rs | rust/datenburg_accel/src/carbon_plot_main.rs | 534-765 | `46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf` |
| crates/carbonplot-core/src/main_plot/xyz.rs | rust/datenburg_accel/src/carbon_plot_main.rs | 766-954 | `46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf` |
| crates/carbonplot-core/src/navigation.rs | rust/datenburg_accel/src/carbon_plot_navigation.rs | 6-23 | `a2aa95e855187f290d0a5f16aaeab868bf1ca120f2c9f917e06690ce3f3a2c72` |
| crates/carbonplot-core/src/navigation.rs | rust/datenburg_accel/src/carbon_plot_navigation_tests.rs | 1-40 | `c39564937cb49131e4ac616ec637461036576b840058317ce18bae50d953dbf9` |
| crates/carbonplot-core/src/numeric.rs | rust/datenburg_accel/src/accurate_numeric.rs | 8-64 | `95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812` |
| crates/carbonplot-core/src/numeric.rs | rust/datenburg_accel/src/accurate_numeric.rs | 286-307 | `95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812` |
| crates/carbonplot-core/src/paint.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 4-30 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-core/src/paint.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 45-80 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-core/src/paint.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 184-189 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-core/src/paint.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 205-252 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-core/src/paint.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 253-279 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-core/src/paint.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 294-445 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-core/src/picking.rs | rust/datenburg_accel/src/carbon_plot_picking.rs | 1-159 | `b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d` |
| crates/carbonplot-core/src/scene3d/api.rs | rust/datenburg_accel/src/carbon_plot_3d.rs | 1181-1448 | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` |
| crates/carbonplot-core/src/scene3d/mod.rs | rust/datenburg_accel/src/carbon_plot_3d.rs | 6-296 | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` |
| crates/carbonplot-core/src/scene3d/mod.rs | rust/datenburg_accel/src/carbon_plot_3d.rs | 1449-1532 | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` |
| crates/carbonplot-core/src/scene3d/raster.rs | rust/datenburg_accel/src/carbon_plot_3d.rs | 806-1180 | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` |
| crates/carbonplot-core/src/scene3d/topology.rs | rust/datenburg_accel/src/carbon_plot_3d.rs | 297-805 | `1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96` |
| crates/carbonplot-core/src/science/field.rs | rust/datenburg_accel/src/carbon_plot_science.rs | 1451-2289 | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` |
| crates/carbonplot-core/src/science/fits.rs | rust/datenburg_accel/src/carbon_plot_science.rs | 608-1450 | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` |
| crates/carbonplot-core/src/science/groups.rs | rust/datenburg_accel/src/carbon_plot_science.rs | 111-607 | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` |
| crates/carbonplot-core/src/science/mod.rs | rust/datenburg_accel/src/carbon_plot_science.rs | 13-110 | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` |
| crates/carbonplot-core/src/science/mod.rs | rust/datenburg_accel/src/carbon_plot_science.rs | 2290-2374 | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` |
| crates/carbonplot-core/src/science/mod.rs | rust/datenburg_accel/src/carbon_plot_science.rs | 2375-2575 | `3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe` |
| crates/carbonplot-core/src/workbook/mod.rs | rust/datenburg_accel/src/carbon_plot_workbook.rs | 311-314 | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` |
| crates/carbonplot-core/src/workbook/mod.rs | rust/datenburg_accel/src/carbon_plot_workbook.rs | 453-507 | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` |
| crates/carbonplot-core/src/workbook/mod.rs | rust/datenburg_accel/src/carbon_plot_workbook.rs | 509-648 | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` |
| crates/carbonplot-core/src/workbook/model.rs | rust/datenburg_accel/src/carbon_plot_workbook.rs | 3-309 | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` |
| crates/carbonplot-core/src/workbook/ranges.rs | rust/datenburg_accel/src/carbon_plot_workbook.rs | 316-431 | `5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6` |
| crates/carbonplot-py/src/layout.rs | rust/datenburg_accel/src/carbon_plot_layout.rs | 1074-1079,1146-1173,1194-1201 | `1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35` |
| crates/carbonplot-qt-codec/src/lib.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 82-183 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-qt-codec/src/lib.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 190-204 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-qt-codec/src/lib.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 205-279 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |
| crates/carbonplot-qt-codec/src/lib.rs | rust/datenburg_accel/src/carbon_plot_paint.rs | 280-292 | `5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d` |

## Renderer assets

- `tools/headless_2d/assets/CarbonPlotSans.ttf` is a subset of DejaVu Sans. The license is in `LICENSE_DEJAVU`.
- The color ramps in `ramps.rs` are short tables sampled from the Matplotlib maps of the same names. Viridis, plasma, inferno and magma are CC0, and cividis and coolwarm come from the publications of their authors.
