# CarbonPlot — bağımsız Rust çekirdeği çıkarma haritası

**İnceleme: 14 Kasım 2026.** Kaynak: `D:/MySoftware/Datenburg` çalışma ağacı. Yalnız statik okuma yapıldı; build/test/guard/uygulama çalıştırılmadı, yeni görüntü alınmadı. Datenburg ve Obsidian değiştirilmedi. Satır sayıları yorum, boş satır ve dosya içi testler dahil fiziksel satırlardır.

**Sonuç:** Rust hesaplama/sahne çekirdeği ayrılabilir. Mevcut CarbonPlot bütünü henüz Qt/Python'dan bağımsız bir Rust renderer değildir: PyO3 sınıfları, Qt byte biçimleri ve host servisleri ayrıştırılmalıdır. Öneri: `carbonplot-core` → isteğe bağlı `carbonplot-qt-codec` / `carbonplot-py` → Datenburg. Harita ayrı sağlayıcı; yeni Rust masaüstü arayüzü ayrı kapsamdır.

Yollar Datenburg köküne göredir. `R = rust/datenburg_accel/src/`, `P = plot/`.

## 1. Rust dosyaları ve satır sayıları

| R altındaki dosya | Satır | Çekirdeğe ait bölüm / ayrılacak bölüm |
|---|---:|---|
| `carbon_plot.rs` | 1.923 | Matris/metin analizi, seri bağları, normalizasyon, PCHIP; PyO3 girişleri ayrılır. |
| `carbon_plot_axes.rs` | 1.633 | Tick/grid, log/ters/kırık eksen, Y2/top-X; birim sağlayıcısı soyutlanır. |
| `carbon_plot_coordinates.rs` | 142 | Veri↔ekran projeksiyonu ve nesne/seri kimliği. |
| `carbon_plot_labels.rs` | 117 | Hostun ölçtüğü kutularla etiket yerleştirme. |
| `carbon_plot_main.rs` | 954 | Ana grafik tipleri, istatistik/geometri, stil ve çerçeve güncellemeleri. |
| `carbon_plot_science.rs` | 2.575 | Tekrar grupları, SD/SE/CI95, fiziksel fitler, contour/surface planı. |
| `carbon_plot_picking.rs` | 159 | Tam çözünürlüklü kaynak noktası indeksi. |
| `carbon_plot_navigation.rs` | 33 | Box-zoom sınır hesabı; PyO3 girişi ayrılır. |
| `carbon_plot_navigation_tests.rs` | 40 | Navigation testleri; üretim çekirdeği değil. |
| `carbon_plot_3d.rs` | 1.535 | Retained f64 sahne, topoloji, kamera, CPU depth raster/pick; PyO3 ayrılır. |
| `carbon_plot_gpu3d.rs` | 68 | 3D sahnenin binary GPU sunumu; PyRef/PyBytes ayrılır. GPU renderer değildir. |
| `carbon_plot_paint.rs` | 445 | Heatmap renk/pick, marker/yol hesabı; Qt path/QPicture codec ayrılır. |
| `carbon_plot_layout.rs` | 2.083 | Panel/recipe, atama, snapshot, legend/Plot Edit politikası; Python transport/state ve sidebar tokenları ayrılır. |
| `carbon_plot_workbook.rs` | 648 | İsteğe bağlı workbook: sayfalar, geçmiş, boyutlar, aralık vurguları; PyO3/menü metinleri ayrılır. |
| `carbon_plot_transport.rs` | 266 | Python/NumPy adaptörü; çekirdeğe girmez. Owned nokta modeli ayrılabilir. |
| **Toplam: 15 dosya** | **12.621** | Saf çekirdeğin nihai büyüklüğü değildir. |

GPU dosyası `carbon_plot_3d.rs:1534` üzerinden `#[path]` alt modülüdür. Navigation testleri de `#[path]` ile alınır; yalnız `lib.rs` içindeki `mod` kayıtları yeterli envanter değildir.

## 2. Dosya → bağımlılık haritası

### Doğrudan modül/sembol ve dış crate kullanımı

`std` koleksiyon/sıralama/atomik/zaman/process kimliği ve sayısal işlemler için kullanılır; aşağıdaki son sütun standart kütüphane dışını gösterir. Manifestte bulunmak, doğrudan kullanım sayılmamıştır.

| Dosya | CarbonPlot içindeki kullandığı yüzey | Diğer Datenburg modülü → sembol | Dış crate |
|---|---|---|---|
| `carbon_plot.rs` | Yok | Yok | `serde`, `serde_json`, `pyo3` |
| `carbon_plot_axes.rs` | Yok | `graphcalc_worksheet::units::temperature_unit_kelvin_affine` (:729, :754) | `serde_json` |
| `carbon_plot_coordinates.rs` | Yok | Yok | `serde`, `serde_json` |
| `carbon_plot_labels.rs` | Yok | Yok | Yalnız `std` |
| `carbon_plot_main.rs` | Yok | `accurate_numeric::{compensated,mean,lerp}`; `plot_distribution::{geometry_json,percentile}` (:3–4, :217) | `serde_json` |
| `carbon_plot_science.rs` | Yok | `accurate_numeric::compensated`; `graphcalc_worksheet::units::temperature_unit_kelvin_affine` (:13, :1140) | `serde_json` |
| `carbon_plot_picking.rs` | `carbon_plot_paint::{mapped,pick}` | Yok | `serde_json` |
| `carbon_plot_navigation.rs` | `carbon_plot_coordinates::Projection`; test alt modülü | Yok | `serde_json`, `pyo3` |
| `carbon_plot_navigation_tests.rs` | Üst modülün `box_bounds`/`Projection` yüzeyi | Yok | `serde_json` |
| `carbon_plot_3d.rs` | `carbon_plot_axes::{main_grid_ticks,nice_ticks_with_step}`; `gpu3d` | `parallel::{install,worker_count}` (:1130, :1343) | `serde`, `serde_json`, `rayon`, `pyo3` |
| `carbon_plot_gpu3d.rs` | `super::*`: `CarbonPlotScene3D`, `Style`, özel vertex/topoloji alanları, `gpu_vertex_color`, `axis_tick_label`, üst modül importları | Yok | `serde_json`, `pyo3` |
| `carbon_plot_paint.rs` | Yok | Yok | `serde_json`, `pyo3` |
| `carbon_plot_layout.rs` | `carbon_plot::{range_text,carbon_plot_analyze_json}`; coordinates `{Projection,new_identity,series_identity}`; main `{MainPaths,prepare,prepare_render,axis_titles,legend_style,rename_series,reframe,restyle_markers}`; axes `{compute_axis_plan,main_grid_ticks,main_tick_label,shared_origin_labels}`; science `compute_science_plan`; labels `layout`; picking `PickIndex`; 3d `{CarbonPlotScene3D,validate_view,raster_plan}`; paint `{path,typed_path,clipped_typed_path,tiles,marker_points,marker_picture,stamp_markers,DENSE_STAMP_MIN_MARKERS}`; transport `{CarbonPlotPoints,from_python,to_python,to_python_render,fingerprint,attach_points}` | Yok | `serde`, `serde_json`, `pyo3`, `numpy` (`ndarray` re-export'u dahil), `sha2` |
| `carbon_plot_workbook.rs` | Yok | Yok; `datasheet_state` opak JSON alanıdır, modül çağrısı değil | `serde`, `serde_json`, `pyo3` |
| `carbon_plot_transport.rs` | Kendi nokta/dict/list/array dönüşümleri | Yok | `numpy`, `pyo3`, `serde_json`, `sha2` |

**İç ayrıştırma engeli:** Layout analiz için PyO3 dönüşlü `carbon_plot_analyze_json` çağırıyor (:591, :692). Anotasyonları silmek yetmez; saf `Result<T, Error>` analiz API'si gerekir. GPU binary kodlayıcı üst sahnenin özel alanlarını okur; aynı core crate içinde kalmalı veya salt okunur sahne görünümü almalıdır.

### Ortak yardımcılar ve çekirdeğe ait olmayan komşular

| Kaynak | Gereken kapanım / karar |
|---|---|
| `R/accurate_numeric.rs` — 307 satır | Yalnız saf `compensated`, `mean`, `lerp`. Dosyanın diğer NumPy/PyO3 ve alan fonksiyonları alınmaz. |
| `R/plot_distribution.rs` — 271 satır | `percentile`, `geometry_json` ve bunların `Distribution/statistics/box/violin/KDE` yardımcıları gerekir. `plot_distribution_geometry` NumPy/PyO3 girişi kalır. Mevcut KDE geometri davranışı korunur. |
| `R/parallel.rs` — 39 satır | Rayon `ThreadPool/ThreadPoolBuilder`, `OnceLock`, en çok 8 worker. Havuz sahibi/thread adı uygulamaya özgü; işlem sırası korunmalı. |
| `R/graphcalc_worksheet/units.rs` | Sıcaklık alias/boyut/affine kataloğu. GraphCalc'ın tamamı taşınmamalı. |
| `R/curve_preparation.rs` | CarbonPlot Rust dosyalarında doğrudan kullanım yok; ayrı `curve_prepare` NumPy/PyO3 yolu. |
| `R/datasheet_charts.rs`, `datasheet_chart_svg.rs`, `datasheet_chart_3d.rs` | CarbonPlot Rust dosyalarına iki yönde doğrudan çağrı yok. Kendi `Chart`/SVG/3D ve örnekleme yolu var; CarbonPlot yerine alınmaz. DataSheets/formül host entegrasyonu ayrı bağdır. |

**Manifest:** `calamine`, `faer`, `realfft`, `memmap2`, `tempfile`, `zip`, `regex`, `scraper`, `statrs`, `windows`, `datenburg_formulas`, `datenburg_table_editor` için CarbonPlot dosyalarında doğrudan kullanım bulunmadı. `datenburg_accel/Cargo.toml` bütünü taşınmaz.

Core başlangıç adayı: `serde`, `serde_json`, CPU raster için `rayon`; cache anahtarı core'da kalırsa `sha2`. JSON'un mevcut `float_roundtrip/arbitrary_precision/preserve_order/raw_value` özellikleri ilk geçişte korunmalı. Python adaptörü `pyo3 0.28`, `numpy 0.28`, transport hash'i için `sha2` kullanır. CarbonPlot CPU çekirdeğinde doğrudan `wgpu`, Qt veya Win32 crate bağı yoktur.

## 3. Ters bağımlılıklar ve native sözleşme

### PyO3 export'ları

`R/lib.rs:203,1167–1186`, `R/metadata.rs:236–244` ve `native/rust_acceleration_contract.py:187–195` aynı **9 CarbonPlot capability** adını içeriyor. Genel native ABI sürümü **11**.

| Export | Rust sahibi | Dış yüzey |
|---|---|---|
| `carbon_plot_analyze_json` | `carbon_plot.rs` | JSON → analiz JSON |
| `carbon_plot_parse_text_json` | `carbon_plot.rs` | TSV/metin → hücre JSON |
| `carbon_plot_heatmap_colors` | `carbon_plot_paint.rs` | Hücre/palet/limit → renkler/limit |
| `carbon_plot_heatmap_pick_cells` | `carbon_plot_paint.rs` | Ekran konumu → painter sıralı aday hücreler |
| `carbon_plot_box_zoom` | `carbon_plot_navigation.rs` | Projeksiyon + köşeler → sınırlar/None |
| `carbon_plot_gpu3d_payload` | `carbon_plot_3d::gpu3d` | Sahne/stil → metadata JSON + bytes |
| `CarbonPlotLayout` | `carbon_plot_layout.rs` | Panel/recipe, render/eksen/hesap/sunum API'si |
| `CarbonPlotWorkbook` | `carbon_plot_workbook.rs` | Sayfa/history/boyut/aralık modeli |
| `CarbonPlotScene3D` | `carbon_plot_3d.rs` | Retained sahne/kamera/frame/raster/pick |

`CarbonPlotPoints`, `#[pyclass(frozen,module="datenburg_accel")]` türüdür; Layout sonucuna tembel indekslenebilir dizi olarak eklenir. Ayrı `add_class` ve capability kaydı yoktur; `len`, indeks/slice, kaynak kimliği ve sahiplik davranışı yine host sözleşmesidir.

Sınıf metotları capability listesinde ayrı sayılmıyor; korunacak aileler:

- **Layout render:** `main_plot_snapshot`, `main_plot_snapshot_json`, `main_plot_render_snapshot`, `main_plot_style`, `main_plot_style_json`, `main_plot_view_json`, `main_plot_screen_key`, `main_plot_tiles`, `main_plot_path`, `main_plot_markers`, `main_plot_marker_picture`, `main_plot_marker_stamp`, `main_plot_pick`; `main_transport_conversions` getter'ı.
- **Layout hesap/kimlik:** `axis_plan_json`, `science_plan_json`, `coordinate_map_json`, `object_identity`, `series_identity_json`, `label_layout`, `main_plot_grid`, `main_plot_tick_label`, `main_plot_shared_origin_labels`, `validate_3d_state_json`, `create_scene_3d`, `scene_3d_raster_plan`.
- **Layout düzen:** `new`, `snapshot_json`, `restore_json`, `workspace_snapshot_json`, `save_active_json`, `set_annotations_json`, `series_bindings_json`, `assign_series_json`, `arrange_series_json`, `set_enabled`, `set_grid`, `set_rows`, `set_columns`, `add_panel`, `select_panel`, `remove_panel`, `swap_panels`; `panel_limit`, `grid_shape`, `placements` getter'ları.
- **Layout sunum:** `presentation_profile_json`, `legend_row_height`, `legend_drag_delta`, `legend_size`, `legend_keys_json`, `legend_order`, `plot_edit_config_json`, `apply_plot_edit_json`, `plot_edit_zero_bounds`, `plot_edit_ticks_json`, `plot_edit_range_json`.
- **Workbook:** `new`, `snapshot_json`, `restore_json`, `apply_json`, `sheet_tab_menu`, `range_highlights_json`.
- **Scene3D:** `new`, `camera_json`, `depth_ready` getter'ı, `ensure_frame`, `labels_json`, `gpu_camera_json`, `navigate_json`, `frame_json`, `raster_frame`, `pick_json`, `statistics_json`.

**Rust ters tüketici:** `lib.rs` dışında `R/plot_publication_profile.rs:135 → carbon_plot_layout::presentation_profile("publication")["plot_edit"]`. Bu çağrı yeni core/shared presentation modülüne yönlendirilmelidir.

### Python dosyası → native çağrı yüzeyi

| P altındaki dosya(lar) | Kullanım |
|---|---|
| `plot_carbon_factory.py` | `CarbonPlotLayout()`, `CarbonPlotWorkbook()`, analyze/parse fonksiyonları; CarbonPlot dışı `SpreadsheetFormulas` enjekte eder. |
| `plot_carbon_service.py` | Enjekte edilen analyze/parse; formül için `SpreadsheetFormulas.restore/evaluate`. |
| `plot_carbon_canvas.py` | `axis_plan_json`, `science_plan_json`, `presentation_profile_json`, `label_layout`, `legend_keys_json`, `legend_order`, `legend_row_height`; doğrudan heatmap renk/pick fonksiyonları. |
| `plot_carbon_main.py` | `main_plot_render_snapshot`, `main_plot_style`, `main_plot_view_json`; harita için ayrı adapter `.scene`. |
| `plot_carbon_main_paint.py` | `main_plot_grid`, `main_plot_tick_label`, `main_plot_shared_origin_labels`, `main_plot_tiles`, `main_plot_path`, `main_plot_markers`, `main_plot_marker_picture`, `main_plot_pick`, `main_plot_screen_key`. |
| `plot_carbon_axis_interaction.py` | `main_plot_style`. |
| `plot_carbon_3d.py` | Layout `create_scene_3d/validate_3d_state_json/scene_3d_raster_plan`; Scene `labels_json/camera_json/navigate_json/ensure_frame/frame_json/raster_frame/pick_json/depth_ready`. |
| `plot_carbon_3d_gpu.py` | `carbon_plot_gpu3d_payload`; Scene `navigate_json/gpu_camera_json`; WebView2 transport/fallback. |
| `plot_carbon_coordinates.py`, `plot_carbon_navigation.py` | `coordinate_map_json`, `series_identity_json`; doğrudan `carbon_plot_box_zoom`. |
| `plot_carbon_legend.py` | `legend_drag_delta`, `legend_size`, `legend_order`. |
| `plot_carbon_edit_runtime.py`, `plot_carbon_workspace.py` | `plot_edit_config_json/apply_plot_edit_json/plot_edit_range_json`; `plot_edit_ticks_json/plot_edit_zero_bounds`. |
| `plot_carbon_dialog.py` | Layout snapshot/presentation/series_bindings/workspace; Workbook snapshot/range_highlights; engine analyze/parse. |
| `plot_carbon_multiplot.py` | Layout save/restore/aktif panel/grid getter-setter/add-remove-swap/assign-arrange; engine analyze. |
| `plot_carbon_workbook_mixin.py` | Workbook `apply_json/restore_json/sheet_tab_menu`. |
| `plot_carbon_overlay_bridge.py`, `plot_carbon_overlay_surface.py` | `object_identity`, `set_annotations_json`; projection/pick yardımcılar üzerinden. |
| `plot_carbon_main_map.py` | `WorldMapNative.request`; CarbonPlot PyO3 API'si değil. |

Diğer `plot_carbon_*` dosyaları (assignment/series dialog, constants, datasheets, overlay_context, range_highlights, scan, sidebar_style, workbook_axes) doğrudan bu export'ları çağırmayan UI/state yardımcılarıdır; dolaylı bağları sürer.

## 4. Qt/Python'a bağlı ve core dışında kalacaklar

| Alan | Sınır |
|---|---|
| PyO3/NumPy | Anotasyonlar, `Python::detach`, `PyResult/PyValueError`, `PyRef/PyBytes/Bound/Py<...>`, dict/list/array dönüşümü, stride/alignment, Python fingerprint ve noktaların slice protokolü adaptörde. Core GIL nesnesi saklamaz; owned Rust veri ve hata türü kullanır. |
| Qt byte biçimleri | `carbon_plot_paint.rs::encode_path` Qt QPainterPath/QDataStream düzeni; `marker_picture` QPIC ayrıştırma/çoğaltma. Rust ile yazılmış olmaları Qt'den bağımsız oldukları anlamına gelmez; ayrı codec gerekir. |
| Painter/font/export | `plot_carbon_canvas/main_paint/workspace/3d.py`: QPainter/QImage/QPicture/QFontMetrics, SVG ve replay. Rust 2D planı bütün metin/marker/overlay çizimini üstlenmiyor. PNG/SVG/EMF/PDF host pipeline'ı core değil. |
| Editör/olaylar | Qt event/timer/tooltip, inline rename, selection, legend/eksen gesture, approved Plot Edit/Overlay editörleri hostta; hesap/validasyon/kimlik core'da. |
| Gizli legacy bağ | `plot_carbon_overlay_surface.py → plot_matplotlib_overlay_surface.py → pyqtgraph.PlotWidget`. Shell `FormulaLineEdit` zinciri de legacy engine bağı taşır. Component independence testi tam uygulama bağımsızlığı değildir. |
| Veri/storage | Pandas/Library/proje arşivi/DataSheets editor/formül motoru/settings/scope/Undo hostta. Workbook `datasheet_state` opak host verisi olarak sürümlenmeli. |
| Pencere | `QSettings`, caption/frame, geometri/splitter/dock hostta. Yeni desktop ürün yapılırsa kullanıcıya özel window bounds/maximized/splitter kalıcılığı ve monitör/DPI görünürlüğü ayrıca uygulanmalı. |
| GPU preview | `plot_carbon_3d_gpu.py`, `shell/local_webview_runtime*`, `assets/carbon_plot_3d_web/`, Three.js ayrı viewer adaptörü. Auto halen CPU; standart bilimsel export CPU. |
| Harita | `world_map/world_map_native.py`, ctypes `world_map_request/world_map_free`, `assets/native/datenburg_world_map.dll`, `rust/datenburg_world_map` ayrı motor. Geo kaynak eşleme/düzeltme, SVG ve kamera katmanı provider/plugin olur. |

## 5. Bağları koparma kararları

| İşlem | Uygulama sınırı |
|---|---|
| **Taşı** | Analiz/axes/coordinates/labels/science/main/picking/navigation/CPU 3D saf parçalarını `carbonplot-core` içine al. İlk geçişte JSON şemalarını koru. Layout domain modeli ve isteğe bağlı Workbook üst katman olsun. |
| **Böl** | Saf `LayoutCore/Scene3D/WorkbookCore` ile eski Python adlarını koruyan wrapper'lar. `main_points: Vec<Py<CarbonPlotPoints>>` wrapper'a; owned nokta/kimlik core'a. Core→wrapper bağı olmayacak. |
| **Kopyala, sonra ortaklaştır** | Numerik üçlü ve distribution saf yardımcı kapanımını birebir, provenance ve parity fixture'larıyla al. Tercihen ortak küçük crate üzerinden Datenburg da aynı implementasyona bağlansın; genel modüller wholesale taşınmasın. |
| **UnitResolver arayüzü** | Doğrulanmış affine/boyut sonucunu enjekte et; Datenburg adaptörü mevcut `temperature_unit_kelvin_affine` fonksiyonuna delege eder. Bağımsız kullanım ayrı ortak katalog sağlayıcısı gerektirir. CarbonPlot içine °C/°F offset veya alias tablosu kopyalanmaz. |
| **Executor arayüzü** | `parallel::install/worker_count` yerine yapılandırılabilir bounded Rayon pool; host ortak pool verebilir. Generic `install` object-safe trait değildir: generic executor veya somut pool handle kullan. Worker/band sayısında byte eşitliği korunur. |
| **Renderer/metrik arayüzü** | Nötr path/marker/primitive/label kutusu ve RGBA frame core'dan; Qt serialization ve font ölçümü adaptörden. İlk ayrımda codec'i koru, yeni Rust renderer'ı sonraki aşama yap. |
| **Presentation ayrımı** | Publication profilini core/shared nötr modüle al, `plot_publication_profile.rs` ters çağrısını yönlendir. Sidebar widget tokenları UI'da; Plot Edit config çevirisi host DTO adaptöründe kalabilir. |
| **Map/annotation arayüzü** | `MapSceneProvider` scene/SVG/kamera/hata sunar; typed annotation/projection/pick sözleşmesi ayrı. Harita motoru ve approved editörler core'a çekilmez. Tam bağımsız overlay çizimi ayrıca renderer ister. |
| **Storage/formül arayüzü** | Core sürümlü snapshot/restore ve atomik validasyon; disk/settings/proje/CSV/XLSX/formül değerlendirme hostta. Core'a değerlendirilmiş değer ve kararlı source identity girer. |
| **Uyumluluk facade'ı** | `datenburg_accel` yeni crate'i dependency olarak kullanır; 9 capability ve Python imzaları korunur. İstenirse ayrı `carbonplot-py`; Datenburg'un tüm capability manifesti yeni projeye kopyalanmaz. |

Korunacaklar: f64 bilimsel veri, source identity, gap/NaN ve sıralama; decimation/downsampling yok. Dense marker stamp yalnız ekranda ≥100.000 marker; export/small-series tam primitive replay. 3D export CPU depth raster + vektör eksen/metin; GPU f32 sunum yanında raw f64/id korunur.

## 6. Mevcut testlerin ayrımı

Sınıflandırma statik okumadır; testlerin geçtiğine dair yeni iddia yok. Karma Python test dosyaları bütün taşınmaz: saf beklenti/fixture core'a aktarılır, mevcut host entegrasyon testi korunur. Aşağıdaki dosya adları `tests/` altındadır.

| Yerleşim | Testler / ayrılacak kapsam |
|---|---|
| **Core: mevcut Rust unit testleri** | `R/carbon_plot{,_3d,_axes,_coordinates,_labels,_layout,_paint,_science,_workbook}.rs` içindeki testler ve `carbon_plot_navigation_tests.rs`. PyO3 üzerinden geçen kısımlar saf API'ye uyarlanır. |
| **Core: native numerik/picking** | `test_carbon_plot_picking.py`; `test_carbon_plot_all_types.py` içindeki histogram/quartile/KDE/SD/fit/gap/band/zero-span; `test_carbon_plot_science.py` numerik; `test_carbon_plot_overlays.py` projection/identity beklentileri. |
| **Core: 3D** | `test_carbon_plot_3d_retention.py`; `test_carbon_plot_3d.py` camera/depth/topology/log/precision; `test_carbon_plot_stability.py` raster budget vakaları. |
| **Core + host smoke: golden** | `test_carbon_plot_3d_raster_golden.py`, `data/carbon_plot_3d_raster_golden.json`; Rust `banded_raster_is_bit_identical_to_the_single_pass`. Hash'ler değiştirilmeden kopyalanır. |
| **Core: heatmap/GPU binary** | `test_carbon_heatmap_native_colors.py` renk/rounding/worker; `test_carbon_heatmap_index.py` aday indeks semantiği; `test_carbon_gpu3d_payload.py` raw f64/id/topoloji/byte parity. Qt renk/pixel oracle'ları hostta. |
| **Böl: layout/workbook** | `test_carbon_plot_assignment_menu.py`, `test_carbon_plot_multiplot.py`, `test_carbon_plot_range_highlights.py`, `test_carbon_plot_series_management.py`, `test_carbon_plot_shared_horizontal.py`, `test_carbon_plot_sheet_tabs.py`: atomiklik/kimlik/restore core'a; UI olayları hostta. |
| **Datenburg: transport/pixel** | `test_carbon_plot_native_transport.py` NumPy/stride/alignment/slice/cache ve Qt byte decode; `test_carbon_plot_render_parity.py`, `test_carbon_plot_dense_markers.py`; `test_carbon_plot_3d.py` Qt export/persistence. |
| **Datenburg: uygulama/editör/ayar** | `test_carbon_plot.py`; `test_carbon_plot_{workspace,datasheets,edit,settings,axes_scales,axis_help,axis_legend_refresh,context,frame_interactions,multiplier_interaction,qt_interaction,toolbar_actions,publication,overlays}.py`; `test_carbon_legend_style.py`. |
| **Host/viewer adaptörü** | `test_carbon_gpu3d_{bridge,host,javascript}.py`; `test_carbon_standalone_{navigation,host_navigation,resources}.py`; `test_carbon_engine_independence.py`. Box-zoom numerik vakaları core'a; font/vendor/WebView/lifecycle/gesture hostta. |
| **Contract/guard** | `test_rust_acceleration_parity.py` Datenburg facade ABI/capabilities için kalır. `test_carbonplot_guard.py` / `tools/carbonplot_guard.py` dondurulmuş politika olarak korunur; yeni core'a eşdeğer golden/doğruluk kapısı eklenir, eskileri gevşetilmez. |
| **Diğer tüketiciler Datenburg'da** | `test_world_map*.py`, `test_publication_profiles.py`, `test_main_plot_engine_menu.py`, `test_default_plot_engine.py`, `test_plot_tab_view_stability.py`, `test_unit_program_architecture.py`, shared settings/Plot Edit/proje/export ve approved Overlay testleri. Harita ayrıca ayrılırsa kendi test kapanımı ayrıca değerlendirilir. |

## 7. Golden görüntü senaryoları

**Mevcut sabit oracle:** `tests/data/carbon_plot_3d_raster_golden.json`: **10 SHA-256**, 760×500 RGBA; 120×120 smooth ve 300×300 steep matrislerde `surface/surface_wire/line_points/points/hidden_line`. Beklentiler yeniden üretilerek geçilmez. Diğer satırlar gelecekte eşlenmiş çekim adaylarıdır; mevcut UI PNG'leri tek başına otomatik golden kabulü değildir.

| Grup | Alınabilecek senaryolar | Başlangıç kanıtı |
|---|---|---|
| **2D ana tipler** | Line/scatter/line+scatter/bar/box/violin/histogram/error-bar/scatter+fit/mean±SD/grouped-bar; NaN/gap, negatif/zero-origin, büyük offset/küçük değer, hata bandı, şeffaf/pattern marker. | `test_carbon_plot_all_types.py`, `_render_parity.py`; `docs/ui-reference/current_carbonplot_main_types.png`. |
| **2D workbook/axes** | Line/smooth/grouped/stacked/area/heatmap/contour; log/ters/kırık Y/Y2/top-X; Celsius/Kelvin/Arrhenius; light/dark/publication, iki legend stili, TR/EN, 2×2 panel. | `_axes_scales.py`, `_science.py`, `_publication.py`; `current_carbonplot_grid.png`, `current_carbonplot_publication.png`. |
| **Yoğun ekran/export** | <100k/≥100k marker; coincident/fractional marker; pan/zoom/hover; monoton olmayan çizgi; PNG/SVG/EMF circle/ellipse ve inspection hariç export. | `_dense_markers.py`, `_native_transport.py`, `_render_parity.py` pixel oracles. |
| **3D CPU** | 10 frozen vaka + ortografik/perspektif; lines/points/line_points/wireframe/surface/surface_wire/hidden_line; delikli/descending/log surface, depth tie, dash/opacity/shape, kamera/resize/DPR ve ekran↔export. | `_3d.py`, `_3d_retention.py`, `_3d_raster_golden.py`; `current_carbonplot_3d_component.png`, `current_carbonplot_3d.png`. |
| **GPU preview** | Aynı raw f64/id/topoloji; destekli surface/scatter/line; unsupported material/context-loss/timeout CPU fallback. Standart export GPU seçiliyken aynı CPU sonucu; preview raster CPU ile bit-eşit varsayılmaz. | `test_carbon_gpu3d_payload.py`, `_host.py`, `_bridge.py`; native GPU kabulü ayrıca. |
| **Haritalar** | Gerçek ülke/il kaynağıyla 2D/3D color/bars/peaks; rotation/zoom, eksik/sıfır değer, custom boundary, palette/legend, SVG/export. Sahte SVG tüketim testi coğrafi üretim golden'ı değildir. | `test_carbon_plot_all_types.py::test_map_modes_draw_native_svg_in_carbon_canvas`, `test_world_map*.py`; ayrı DLL/offline veri sabitlenir. |
| **Overlay'ler** | Point/Text/Line/Split Line/Box/Circle/Triangle/Polygon/Scan; lock/anchor/rotate/snap 10 px, log/kırık/Y2, çoklu panel, restart/Undo/proje, selection/HUD hariç PNG/SVG/EMF. 3D dünya-koordinatlı annotation mevcut kapsam değil. | `test_carbon_plot_overlays.py`, `current_carbonplot_overlays.png`; approved Point/Text/Scan görüntüleri değişmez. |

Yeni çekimlerde veri/id, boyut, kamera, font bytes, stil, tema, DPR (1/1.25/1.5/2) ve export scale sabitlenir. 2D aynı Qt/font koşullarında; CPU 3D frozen RGBA bytes ile kıyaslanır. Bu görevde çekim yapılmadı.

## 8. Risk ve aşamalı süre tahmini

| Risk | Düzey | Kabul sınırı |
|---|---|---|
| PyO3/Qt codec/domain karışımı | Yüksek | Saf API + wrapper/codec ayrımı, eski hostta byte/pixel eşitliği. |
| Kimlik/null/gap/signed-zero/stride/cache | Yüksek | Mutasyon/stil/kamera/restart boyunca aynı değer/pick receipt, tam çözünürlük. |
| Birim/numerik yardımcı çatallanması | Yüksek | Tek katalog sahibi, helper provenance/parity; lokal sıcaklık aritmetiği yok. |
| 3D parallel/depth ve font/platform farkı | Yüksek | Frozen raster, band/worker eşitliği; ayrı sabit fontlu host kabulü. |
| Map/overlay/GPU'yu hazır core saymak | Yüksek | Ayrı provider/renderer kapsamı; legacy overlay zinciri ve WebView native kabulü açık. |
| Recipe/ABI/publication ters çağrısı | Orta–yüksek | Sürümlü DTO, atomik restore, facade parity ve proje round-trip. |
| Mevcut kabulü tamamlanmış varsaymak | Yüksek | `carbonplot-program-result-2026-11-14.md` tam-ağaç/native/setup kabulünü açık bırakıyor; bu analiz bunu kapatmıyor. |

Bir deneyimli Rust/PyO3 geliştirici, iş günü ≈ 6–8 saat; kaynak okumaya dayalı tahmindir, ölçülmüş teslim süresi değildir.

| Aşama | Teslim sınırı | İş günü |
|---|---|---:|
| 1 | API/DTO ve golden/fixture envanterini dondurma | 1–2 |
| 2 | Core crate, numerik/distribution, unit/executor sınırı | 2–3 |
| 3 | Analiz/axes/science/main/layout/workbook saf API ayrımı | 3–5 |
| 4 | Retained CPU 3D, binary payload, Qt codec/PyO3 ayrımı | 3–5 |
| 5 | Datenburg facade/capability/publication/persistence uyumu | 2–3 |
| 6 | Core test aktarımı ve golden/numerik/transport regresyonları | 3–5 |
| 7 | İzole native/DPI/export, paket/lisans/doküman kabulü | 2–4 |
| **Temel çıkarma** | **Mevcut Qt/Python adaptörüyle aynı Datenburg davranışı + bağımsız Rust core** | **16–27 gün (~3–6 hafta)** |

Ek kapsam: Qt'siz 2D metin/marker/overlay/export renderer **10–20 gün**; bağımsız harita plugin'i/veri paketleme **4–8 gün**; ayrı GPU viewer entegrasyonu/kabulü **5–10 gün**. Temel tahmine dahil değildir. Tam desktop ürünün UI/editör/pencere kalıcılığı/kurulum işi ayrıca planlanmalıdır.

### Kaynak dayanakları

- [Guard](../Datenburg/docs/carbonplot-guard.md), [standalone parity](../Datenburg/docs/carbonplot-standalone-parity-2026-11-14.md), [engine-removal sınırları](../Datenburg/docs/engine-removal-checklist.md).
- [3D kapsamı](../Datenburg/docs/carbonplot-3d-engine-2026-11-13.md), [overlay sınırları](../Datenburg/docs/carbonplot-2d-overlays-2026-11-13.md), [GPU tasarımı](../Datenburg/docs/carbonplot-gpu3d-design-2026-11-14.md).
- [Program sonucu/açık kabul](../Datenburg/docs/carbonplot-program-result-2026-11-14.md), [özellik kontrol listesi](../Datenburg/docs/carbonplot-feature-parity-2026-11-14.md), [aktarımı planı](../Datenburg/docs/carbonplot-qtgraph-migration-plan-2026-11-13.md).
- [Rust export](../Datenburg/rust/datenburg_accel/src/lib.rs), [Rust capabilities](../Datenburg/rust/datenburg_accel/src/metadata.rs), [Python contract](../Datenburg/native/rust_acceleration_contract.py), [Cargo manifest](../Datenburg/rust/datenburg_accel/Cargo.toml).
