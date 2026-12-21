# API sözleşmesi — Aşama 1

14 Kasım 2026 tarihli Datenburg çalışma ağacındaki yüzey dondurulmuştur. Kaynak hash’leri [PROVENANCE.md](PROVENANCE.md) içindedir. Bu belge uygulama veya yeni ABI değildir.
Kayıt: `rust/datenburg_accel/src/lib.rs:1167–1186`; capability adları `metadata.rs` ve `native/rust_acceleration_contract.py` ile eşleşir. Datenburg genel native ABI sürümü 11’dir; bağımsız core için ABI 11 ilan edilmez.

## Dokuz capability

| Ad | Mevcut rol |
|---|---|
| `carbon_plot_analyze_json` | Analiz JSON → analiz JSON |
| `carbon_plot_parse_text_json` | Metin → hücre JSON |
| `carbon_plot_heatmap_colors` | Hücreler/palet/limit → ARGB renkler ve etkin limit |
| `carbon_plot_heatmap_pick_cells` | Plot/shape/konum → ters painter sıralı adaylar |
| `carbon_plot_box_zoom` | Projeksiyon JSON/köşeler → sınırlar veya None |
| `carbon_plot_gpu3d_payload` | Retained sahne/stil → metadata JSON ve bytes |
| `CarbonPlotLayout` | Panel, düzen, hesap, kimlik ve sunum sınıfı |
| `CarbonPlotWorkbook` | Sayfa, geçmiş, boyut ve aralık sınıfı |
| `CarbonPlotScene3D` | Retained f64 sahne, kamera, frame, raster ve pick sınıfı |

## İmza ve tür okuma kuralları

Aşağıdaki imzalar gerçek `#[pyfunction]` / `#[pymethods]` kaynak imzalarıdır. `Python`, `PyRef`, `Bound`, `Py` ve `&self` Python çağrı argümanı değildir. `new` Python constructor’ıdır. Getter’lar parantezsiz property’dir. `String` JSON demek değildir: kimlik ve tick metni düz string’dir.
`&str` Python `str`; `f64` float; `usize/u64` negatif olmayan int; sabit diziler sabit uzunluklu sequence; `Vec` list; tuple tuple; `Option` None veya iç türdür. `PyResult<T>` başarıda T, hata halinde Python exception’dır. `()` Python None; `PyBytes` bytes; `PyArray2<f64>` NumPy float64 N×2; `Py<PyAny>` aşağıdaki main snapshot transport nesnesidir.
JSON serileştirme/ayrıştırma ve domain `Result<_, String>` hataları genellikle `ValueError` olur. Python/NumPy dönüşümü ve argüman extraction hataları `TypeError`, `OverflowError` gibi PyO3 hatalarını da iletebilir. Option None, JSON `null`, boş aday listesi ve hata exception’ı birbirinin yerine geçmez.
Her metotta girdi/çıktı türü imzada, JSON alan ailesi açıklamada gösterilmiştir. Hata satırındaki doğrudan metinler yalnız ilgili wrapper’a aittir; delege edilen validasyonlar ayrıca geçerlidir. Genel atomiklik vaadi yoktur: özellikle main style/view yolları request/cache alanlarını hata öncesinde değiştirebilir.

## Serbest fonksiyonlar

### carbon_plot_analyze_json

Kaynak: `rust/datenburg_accel/src/carbon_plot.rs:1703`.

```rust
fn carbon_plot_analyze_json(request_json: &str) -> PyResult<String>
```

AnalyzeRequest → AnalyzeResponse (tam alan/tür tablosu aşağıda); bozuk request için `Invalid CarbonPlot request JSON: ...` ValueError; boş/geçersiz veri domain sonucu response ok/empty/message ile bildirilir.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### carbon_plot_parse_text_json

Kaynak: `rust/datenburg_accel/src/carbon_plot.rs:1711`.

```rust
fn carbon_plot_parse_text_json(text: &str) -> PyResult<String>
```

TSV/clipboard metni → `{"ok":true,"cells":[["A","1"]]}`; hücreler string, boş metin de hücre parser davranışını korur.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### carbon_plot_heatmap_pick_cells

Kaynak: `rust/datenburg_accel/src/carbon_plot_paint.rs:7`.

```rust
fn carbon_plot_heatmap_pick_cells(
    plot: [f64; 4], shape: [usize; 2], position: [f64; 2],
) -> Vec<(usize, usize)>
```

Plot=[left,top,width,height], shape=[rows,columns], position=[x,y]. En fazla dört (row,column), ters painter sırası; bu liste nihai containment sonucu değildir. Sıfır shape/nonfinite/nonpositive viewport → [].

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### carbon_plot_heatmap_colors

Kaynak: `rust/datenburg_accel/src/carbon_plot_paint.rs:34`.

```rust
fn carbon_plot_heatmap_colors(
    py: pyo3::Python<'_>,
    cells: Vec<Vec<Option<f64>>>,
    stops: Vec<[u8; 3]>,
    limits: [f64; 2],
    logarithmic: bool,
) -> (Vec<Vec<Option<u32>>>, [f64; 2])
```

Ragged Option<f64> matris → aynı şekilli Option<u32> ARGB matris ve etkin limit. None/nonfinite hücre → None; boş palet [2,132,199], tek stop sabit renk; ties-even rounding. Log etkinse pozitif verilerden log10 limit (pozitif yoksa [0,1]); aksi halde verilen limit.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### carbon_plot_box_zoom

Kaynak: `rust/datenburg_accel/src/carbon_plot_navigation.rs:25`.

```rust
fn carbon_plot_box_zoom(projection_json: &str, corners: [[f64; 2]; 2]) -> PyResult<Option<[f64; 4]>>
```

Projection ve Break şemaları; noktalar `[[x,y],...]`; map çıktısı `[[x,y],null,...]`. Box zoom `[xmin,xmax,ymin,ymax]` veya None; geçersiz projection ValueError.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### carbon_plot_gpu3d_payload

Kaynak: `rust/datenburg_accel/src/carbon_plot_gpu3d.rs:4`.

```rust
fn carbon_plot_gpu3d_payload<'py>(
    py: Python<'py>, scene: PyRef<'py, CarbonPlotScene3D>, style_json: &str,
) -> PyResult<(String, Bound<'py, PyBytes>)>
```

CarbonPlotScene3D nesnesi + Style JSON → (GPU metadata JSON string, little-endian bytes). Şema ve binary düzeni aşağıdadır.

Hata davranışı: Doğrudan ValueError: `Unsupported GPU material or palette`; `GPU preview does not support this marker, opacity or line pattern; use CPU`; `GPU coordinate or identity exceeds binary range`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

## CarbonPlotLayout

### validate_3d_state_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:918`.

```rust
fn validate_3d_state_json(&self,state_json:&str)->PyResult<String>
```

ViewState JSON → normalize edilmiş ViewState JSON; camera doğrulanır, material null veya desteklenen mode, lighting bool.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### create_scene_3d

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:922`.

```rust
fn create_scene_3d(&self,input_json:&str)->PyResult<crate::carbon_plot_3d::CarbonPlotScene3D>
```

Scene Input JSON → CarbonPlotScene3D nesnesi; retained owned f64 geometri, kaynak id ve topology.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### scene_3d_raster_plan

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:925`.

```rust
fn scene_3d_raster_plan(&self, width: f64, height: f64, dpr: f64, export_scale: f64,
        antialias: bool, interacting: bool) -> PyResult<(usize, usize, f64)>
```

width/height/dpr/export_scale ve iki bool → (fiziksel width,height,ratio). Her boyut≥32 ve≤8192, alan≤16777216; geçersiz finite/pozitif koşullar ValueError.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### set_annotations_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:930`.

```rust
fn set_annotations_json(&mut self, panel: &str, annotations_json: &str) -> PyResult<String>
```

panel id + AnnotationState JSON (overlays/scan_overlays) → Layout Document JSON; mevcut panel gerekir, annotation kind/id doğrulanır.

Hata davranışı: Doğrudan ValueError: `Plot no longer exists.`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### object_identity

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:937`.

```rust
fn object_identity(&self) -> String
```

Identity: object_identity yeni düz string; series_identity_json `[graph,binding]` JSON metni; binding id varsa id, yoksa x_sheet/y_sheet/x_range/y_range/pivot nesnesi. legend_keys_json sonuç listesinde her eleman `[identity,occurrence]` JSON string.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### coordinate_map_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:940`.

```rust
fn coordinate_map_json(&self, projection_json: &str, points_json: &str, from_screen: bool) -> PyResult<String>
```

Projection ve Break şemaları; noktalar `[[x,y],...]`; map çıktısı `[[x,y],null,...]`. Box zoom `[xmin,xmax,ymin,ymax]` veya None; geçersiz projection ValueError.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### series_identity_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:947`.

```rust
fn series_identity_json(&self, graph: &str, series_json: &str) -> PyResult<String>
```

Identity: object_identity yeni düz string; series_identity_json `[graph,binding]` JSON metni; binding id varsa id, yoksa x_sheet/y_sheet/x_range/y_range/pivot nesnesi. legend_keys_json sonuç listesinde her eleman `[identity,occurrence]` JSON string.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_style

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:954`.

```rust
fn main_plot_style(
        &mut self,
        py: Python<'_>,
        config: &Bound<'_, PyAny>,
        styles: &Bound<'_, PyAny>,
        names: Option<Vec<String>>,
    ) -> PyResult<Py<PyAny>>
```

Python annotation: `#[pyo3(signature = (config, styles, names=None))]`.

Main request/result/config/style/screen şemaları. Snapshot/style JSON sürümleri JSON string, Python sürümleri dict/list/array transport döndürür. Pick tuple=(series,index,data_x,data_y,screen_x,screen_y) veya None. Path/tiles/picture Qt codec bytes; marker_stamp RGBA veya None (≥100000 marker). Grid=(major,minor); view camera=[yaw,pitch].

Hata davranışı: Doğrudan ValueError: `No main scene`; `Chart type change requires scene preparation`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_render_snapshot

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1015`.

```rust
fn main_plot_render_snapshot(
        &mut self,
        py: Python<'_>,
        payload: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>>
```

Main request/result/config/style/screen şemaları. Snapshot/style JSON sürümleri JSON string, Python sürümleri dict/list/array transport döndürür. Pick tuple=(series,index,data_x,data_y,screen_x,screen_y) veya None. Path/tiles/picture Qt codec bytes; marker_stamp RGBA veya None (≥100000 marker). Grid=(major,minor); view camera=[yaw,pitch].

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_tiles

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1074`.

```rust
fn main_plot_tiles(&self, py: Python<'_>, index: usize, domain: [f64; 4], plot: [f64; 4], dpr: f64, margin: f64)
        -> PyResult<Option<Vec<(f64, f64, Py<pyo3::types::PyBytes>)>>>
```

index/domain/plot/dpr/margin → None veya (left,right,Qt path bytes) listesi; bulunmayan native path ValueError.

Hata davranışı: Doğrudan ValueError: `No native path`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_screen_key

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1085`.

```rust
fn main_plot_screen_key(&self, state_json: &str, data_layer: bool) -> PyResult<Option<String>>
```

Python annotation: `#[pyo3(signature = (state_json, data_layer=false))]`.

Screen state JSON + data_layer=false → digest string veya None; uygunluk/anahtar alan politikası aşağıdadır.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_grid

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1128`.

```rust
fn main_plot_grid(&self, axis: &str, minimum: f64, maximum: f64, width: f64, height: f64)
        -> PyResult<(Vec<f64>, Vec<f64>)>
```

axis/minimum/maximum/width/height → (major tick list,minor tick list); hazır main scene config kullanılır.

Hata davranışı: Doğrudan ValueError: `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_shared_origin_labels

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1134`.

```rust
fn main_plot_shared_origin_labels(&self, x: [f64; 4], y: [f64; 4]) -> bool
```

x/y dört elemanlı geometri → bool; JSON veya string dönmez.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### main_plot_tick_label

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1138`.

```rust
fn main_plot_tick_label(&self, value: f64, axis: &str) -> PyResult<String>
```

value/axis → düz label string; hazır main scene axis_powers ve digit config kullanılır.

Hata davranışı: Doğrudan ValueError: `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_path

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1147`.

```rust
fn main_plot_path<'py>(
        &self,
        py: Python<'py>,
        index: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        clip_margin: Option<f64>,
    ) -> PyResult<Bound<'py, pyo3::types::PyBytes>>
```

Python annotation: `#[pyo3(signature = (index, domain, plot, clip_margin=None))]`.

index/domain/plot/clip_margin → Qt QPainterPath/QDataStream bytes; clip_margin None/geçersizse unclipped yol. Hazır main scene gerekir.

Hata davranışı: Doğrudan ValueError: `No main scene`; `No native path`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_markers

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1175`.

```rust
fn main_plot_markers<'py>(
        &self,
        py: Python<'py>,
        series: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        clip_margin: Option<f64>,
    ) -> PyResult<(String, Bound<'py, numpy::PyArray2<f64>>)>
```

Python annotation: `#[pyo3(signature = (series, domain, plot, clip_margin=None))]`.

series/domain/plot/clip_margin → (shape string, NumPy float64 N×2 screen coordinate array). Hazır main request gerekir.

Hata davranışı: Doğrudan ValueError: `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_marker_picture

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1194`.

```rust
fn main_plot_marker_picture(&self, py: Python<'_>, series: usize, domain: [f64;4], plot: [f64;4], margin: f64,
        template: &[u8]) -> PyResult<Option<Py<pyo3::types::PyBytes>>>
```

series/domain/plot/margin/template QPIC bytes → Qt QPicture bytes veya None (desteklenmeyen template/fallback). Hazır main request gerekir.

Hata davranışı: Doğrudan ValueError: `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_marker_stamp

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1204`.

```rust
fn main_plot_marker_stamp(&self, py: Python<'_>, series: usize, domain: [f64;4], plot: [f64;4], margin: f64,
        sprite: &[u8], sprite_size: [usize;2], anchor: [f64;2], size: [usize;2], dpr: f64)
        -> PyResult<Option<Py<pyo3::types::PyBytes>>>
```

series/domain/plot/margin + sprite bytes/sprite_size/anchor/size/dpr → premultiplied ARGB32 little-endian bytes veya None. RGBA 3D raster ile karıştırılmaz; kaynakta ve görünümde≥100000 marker gerekir.

Hata davranışı: Doğrudan ValueError: `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_pick

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1220`.

```rust
fn main_plot_pick(
        &self,
        py: Python<'_>,
        domain: [f64; 4],
        plot: [f64; 4],
        position: [f64; 2],
        radius: f64,
    ) -> PyResult<Option<(usize, usize, f64, f64, f64, f64)>>
```

domain/plot/position/radius → (series,index,data_x,data_y,screen_x,screen_y) veya None; retained indeks veya aynı tam tarama semantiği. Hazır main request gerekir.

Hata davranışı: Doğrudan ValueError: `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_snapshot

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1239`.

```rust
fn main_plot_snapshot(
        &mut self,
        py: Python<'_>,
        payload: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>>
```

Main request/result/config/style/screen şemaları. Snapshot/style JSON sürümleri JSON string, Python sürümleri dict/list/array transport döndürür. Pick tuple=(series,index,data_x,data_y,screen_x,screen_y) veya None. Path/tiles/picture Qt codec bytes; marker_stamp RGBA veya None (≥100000 marker). Grid=(major,minor); view camera=[yaw,pitch].

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### label_layout

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1257`.

```rust
fn label_layout(
        &self,
        py: Python<'_>,
        markers: Vec<[f64; 2]>,
        candidates: Vec<(f64, f64, String, f64)>,
        plot: [f64; 4],
    ) -> Vec<(usize, [f64; 4])>
```

Host ölçümlü markers=[x,y], candidates=(x,y,text,width), plot=[left,top,width,height] → (candidate_index,[x,y,w,h]) listesi; sıralama/duplicate/offset politikası korunur.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### main_plot_snapshot_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1268`.

```rust
fn main_plot_snapshot_json(&mut self, request_json: &str) -> PyResult<String>
```

Main request/result/config/style/screen şemaları. Snapshot/style JSON sürümleri JSON string, Python sürümleri dict/list/array transport döndürür. Pick tuple=(series,index,data_x,data_y,screen_x,screen_y) veya None. Path/tiles/picture Qt codec bytes; marker_stamp RGBA veya None (≥100000 marker). Grid=(major,minor); view camera=[yaw,pitch].

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_view_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1280`.

```rust
fn main_plot_view_json(&mut self, camera_json: &str) -> PyResult<String>
```

camera JSON [yaw,pitch] → Main result zarfı JSON; finite kamera ve hazır main scene gerekir.

Hata davranışı: Doğrudan ValueError: `Invalid CarbonPlot camera`; `No main scene`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_plot_style_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1299`.

```rust
fn main_plot_style_json(
        &mut self,
        config_json: &str,
        styles_json: &str,
        names: Option<Vec<String>>,
    ) -> PyResult<String>
```

Python annotation: `#[pyo3(signature = (config_json, styles_json, names=None))]`.

Main request/result/config/style/screen şemaları. Snapshot/style JSON sürümleri JSON string, Python sürümleri dict/list/array transport döndürür. Pick tuple=(series,index,data_x,data_y,screen_x,screen_y) veya None. Path/tiles/picture Qt codec bytes; marker_stamp RGBA veya None (≥100000 marker). Grid=(major,minor); view camera=[yaw,pitch].

Hata davranışı: Doğrudan ValueError: `No main scene`; `Chart type change requires scene preparation`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### presentation_profile_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1354`.

```rust
fn presentation_profile_json(&self, theme: &str) -> String
```

Theme string → presentation profile JSON (plot_edit ve widget/sidebar sunum alanları); seçilen profilin mevcut fallback davranışı korunur.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### axis_plan_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1358`.

```rust
fn axis_plan_json(&self, request_json: &str) -> PyResult<String>
```

Axis request JSON → {auto_bounds,x_domain,y_domain,use_log_x,use_log_y,reverse_x,reverse_y,x_ticks,x_minor_ticks,y_ticks,y_minor_ticks,y_break,y2,top_x,omitted_nonpositive,...}; alt planlar alan sözlüğündedir.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### legend_row_height

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1367`.

```rust
fn legend_row_height(&self, font_height: f64) -> PyResult<f64>
```

Düz tipler imzada; row_height=max(font_height+5,20), drag round(delta*dpr)/dpr; size viewport ile sınırlanır. order stale/duplicate order kayıtlarını süzer; kaynak keys benzersiz ve boş olmayan olmalı.

Hata davranışı: Doğrudan ValueError: `Invalid legend font height`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### legend_drag_delta

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1376`.

```rust
fn legend_drag_delta(&self, delta: [f64; 2], dpr: f64) -> PyResult<(f64, f64)>
```

Düz tipler imzada; row_height=max(font_height+5,20), drag round(delta*dpr)/dpr; size viewport ile sınırlanır. order stale/duplicate order kayıtlarını süzer; kaynak keys benzersiz ve boş olmayan olmalı.

Hata davranışı: Doğrudan ValueError: `Invalid legend drag geometry`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### legend_size

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1384`.

```rust
fn legend_size(&self, requested: [f64; 2], viewport: [f64; 2], minimum: [f64; 2]) -> PyResult<(f64, f64)>
```

Düz tipler imzada; row_height=max(font_height+5,20), drag round(delta*dpr)/dpr; size viewport ile sınırlanır. order stale/duplicate order kayıtlarını süzer; kaynak keys benzersiz ve boş olmayan olmalı.

Hata davranışı: Doğrudan ValueError: `Invalid legend size`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### legend_keys_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1394`.

```rust
fn legend_keys_json(&self, definitions_json: &str) -> PyResult<Vec<String>>
```

Identity: object_identity yeni düz string; series_identity_json `[graph,binding]` JSON metni; binding id varsa id, yoksa x_sheet/y_sheet/x_range/y_range/pivot nesnesi. legend_keys_json sonuç listesinde her eleman `[identity,occurrence]` JSON string.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### legend_order

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1408`.

```rust
fn legend_order(&self, keys: Vec<String>, order: Vec<String>, selected: Option<Vec<String>>, first: bool) -> PyResult<Vec<String>>
```

Python annotation: `#[pyo3(signature = (keys, order, selected=None, first=true))]`.

Düz tipler imzada; row_height=max(font_height+5,20), drag round(delta*dpr)/dpr; size viewport ile sınırlanır. order stale/duplicate order kayıtlarını süzer; kaynak keys benzersiz ve boş olmayan olmalı.

Hata davranışı: Doğrudan ValueError: `Legend source identities must be unique`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### science_plan_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1422`.

```rust
fn science_plan_json(&self, request_json: &str) -> PyResult<String>
```

Science request JSON → {replicate,effective_series,fits,fit_notes,contour,surface_3d}. Fit başarısızlığı fit_notes, contour/surface uygunluğu valid/note ile de bildirilebilir.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### series_bindings_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1430`.

```rust
fn series_bindings_json(&self, state_json: &str, action_json: &str) -> PyResult<String>
```

SeriesBindings ve HorizontalRange; action=draft/shared/commit/remove. draft → {definition,own_x}, diğerleri → bindings. shared için binding/sheet_cells; commit için definition/own_x/index/existing_series; remove için index/existing_series.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### plot_edit_config_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1439`.

```rust
fn plot_edit_config_json(
        &self,
        snapshot_json: &str,
        defaults_json: &str,
    ) -> PyResult<String>
```

Plot Edit: snapshot={analysis,recipe,plot_edit,axis_auto,...}; config ve series kayıpsız host JSON. ticks çıktısı {major:[number],minor:[number]}, geçersiz aşama/aralıkta boş; count≤1000, subdivisions≤50. range=[min,max], automatic=[xmin,xmax,ymin,ymax].

Hata davranışı: Doğrudan ValueError: `Invalid config`; `Invalid saved config`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### apply_plot_edit_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1504`.

```rust
fn apply_plot_edit_json(
        &self,
        snapshot_json: &str,
        config_json: &str,
        series_json: &str,
    ) -> PyResult<String>
```

Plot Edit: snapshot={analysis,recipe,plot_edit,axis_auto,...}; config ve series kayıpsız host JSON. ticks çıktısı {major:[number],minor:[number]}, geçersiz aşama/aralıkta boş; count≤1000, subdivisions≤50. range=[min,max], automatic=[xmin,xmax,ymin,ymax].

Hata davranışı: Doğrudan ValueError: `Unsupported CarbonPlot chart type`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### plot_edit_zero_bounds

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1545`.

```rust
fn plot_edit_zero_bounds(&self, mut bounds: [f64; 4], config_json: &str,
        numeric_x: bool, log_x: bool, log_y: bool) -> PyResult<[f64; 4]>
```

Plot Edit: snapshot={analysis,recipe,plot_edit,axis_auto,...}; config ve series kayıpsız host JSON. ticks çıktısı {major:[number],minor:[number]}, geçersiz aşama/aralıkta boş; count≤1000, subdivisions≤50. range=[min,max], automatic=[xmin,xmax,ymin,ymax].

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### plot_edit_ticks_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1558`.

```rust
fn plot_edit_ticks_json(
        &self,
        minimum: f64,
        maximum: f64,
        step: f64,
        subdivisions: usize,
    ) -> String
```

Plot Edit: snapshot={analysis,recipe,plot_edit,axis_auto,...}; config ve series kayıpsız host JSON. ticks çıktısı {major:[number],minor:[number]}, geçersiz aşama/aralıkta boş; count≤1000, subdivisions≤50. range=[min,max], automatic=[xmin,xmax,ymin,ymax].

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### plot_edit_range_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1593`.

```rust
fn plot_edit_range_json(
        &self,
        snapshot_json: &str,
        axis: &str,
        range_json: &str,
        automatic_json: &str,
        reset: bool,
    ) -> PyResult<String>
```

Plot Edit: snapshot={analysis,recipe,plot_edit,axis_auto,...}; config ve series kayıpsız host JSON. ticks çıktısı {major:[number],minor:[number]}, geçersiz aşama/aralıkta boş; count≤1000, subdivisions≤50. range=[min,max], automatic=[xmin,xmax,ymin,ymax].

Hata davranışı: Doğrudan ValueError: `Invalid axis`; `Invalid axis range`; `Log range must be positive`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### new

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1653`.

```rust
fn new() -> Self
```

Python annotation: `#[new]`.

Argüman yok → varsayılan CarbonPlotLayout nesnesi.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### panel_limit

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1668`.

```rust
fn panel_limit(&self) -> usize
```

Python annotation: `#[getter]`.

Salt okunur property int=8; argüman yok.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### grid_shape

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1673`.

```rust
fn grid_shape(&self) -> (usize, usize)
```

Python annotation: `#[getter]`.

Salt okunur property (rows,columns); argüman yok.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### placements

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1678`.

```rust
fn placements(&self) -> Vec<(String, usize, usize)>
```

Python annotation: `#[getter]`.

Salt okunur property [(panel_id,row,column)]; sıfır tabanlı grid yerleşimi.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### set_grid

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1688`.

```rust
fn set_grid(&mut self, rows: usize, columns: usize) -> PyResult<String>
```

rows/columns usize → Layout Document JSON; 1..8 aralığı ve panel kapasitesi doğrulanır.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### set_rows

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1695`.

```rust
fn set_rows(&mut self, rows: usize) -> PyResult<String>
```

rows usize → Layout Document JSON; mevcut panel sayısını sığdırmak için columns büyüyebilir.

Hata davranışı: Doğrudan ValueError: `Use 1–8 rows.`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### set_columns

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1707`.

```rust
fn set_columns(&mut self, columns: usize) -> PyResult<String>
```

columns usize → Layout Document JSON; mevcut panel sayısını sığdırmak için rows büyüyebilir.

Hata davranışı: Doğrudan ValueError: `Use 1–8 columns.`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### snapshot_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1719`.

```rust
fn snapshot_json(&self) -> PyResult<String>
```

Argüman yok → Layout Document JSON (version,enabled,active,next_id,panels,grid). grid null veya {rows,columns}.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### workspace_snapshot_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1723`.

```rust
fn workspace_snapshot_json(&self, analysis_json: &str) -> PyResult<String>
```

AnalyzeResponse JSON → {analysis,recipe} workspace snapshot JSON; aktif Recipe kullanılır ve boş/geçersiz veri reddedilir.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### save_active_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1731`.

```rust
fn save_active_json(&mut self, recipe_json: &str) -> PyResult<String>
```

Recipe JSON → Layout Document JSON; recipe validate edilir ve aktif panele kaydedilir.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### set_enabled

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1740`.

```rust
fn set_enabled(&mut self, enabled: bool) -> PyResult<String>
```

enabled bool → Layout Document JSON; tek paneli etkinleştirmek ikinci boş paneli oluşturabilir.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### add_panel

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1750`.

```rust
fn add_panel(&mut self) -> PyResult<String>
```

Argüman yok → Layout Document JSON; limit ve mevcut görünüm/binding politikası korunur.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### select_panel

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1755`.

```rust
fn select_panel(&mut self, id: &str) -> PyResult<String>
```

id string → Layout Document JSON; bilinmeyen id ValueError.

Hata davranışı: Doğrudan ValueError: `Unknown plot.`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### remove_panel

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1763`.

```rust
fn remove_panel(&mut self, id: &str) -> PyResult<String>
```

id string → Layout Document JSON; bilinmeyen/son panel validasyonu uygulanır.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### swap_panels

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1768`.

```rust
fn swap_panels(&mut self, source: &str, target: &str) -> PyResult<String>
```

source/target id string → Layout Document JSON; tüm panel recipe/identity birlikte taşınır.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### assign_series_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1775`.

```rust
fn assign_series_json(&mut self, request_json: &str) -> PyResult<String>
```

Request JSON: indices=[usize], target=panel id veya null (yeni panel), source_definitions/target_definitions=[definition], sheet_cells={sheet:cells}, lang → Layout Document JSON. Source aktif paneldir; clone doğrulaması başarısızsa document korunur.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### arrange_series_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1786`.

```rust
fn arrange_series_json(&mut self, request_json: &str) -> PyResult<String>
```

Request JSON: expected=Layout Document, lang, new_panels=usize, definitions={panel:[definition]}, assignments=[{source,index,target}], sheet_cells. target mevcut id veya new:N olabilir. Çıktı Layout Document JSON; stale expected/duplicate/invalid assignment ValueError.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### restore_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_layout.rs:1805`.

```rust
fn restore_json(&mut self, document_json: &str) -> PyResult<String>
```

Layout Document JSON → Layout Document JSON; parse/validate tamamlandıktan sonra state atanır; legacy default politikası korunur.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### main_transport_conversions (alan getter’ı)

`#[pyo3(get)] main_transport_conversions: u64` — Python int, salt okunur; yeni snapshot transport dönüşümlerini sayar (wrapping). `carbon_plot_layout.rs:846`. Domain hatası yok.

## CarbonPlotWorkbook

### sheet_tab_menu

Kaynak: `rust/datenburg_accel/src/carbon_plot_workbook.rs:434`.

```rust
fn sheet_tab_menu(&self, id: &str, language: &str) -> Vec<(String, String, bool)>
```

Workbook / Range (şema tablosu). `snapshot_json`, `apply_json`, `restore_json` çıktısı `{document,can_undo,can_redo}`; restore girdisi yalnız Document. Menu bilinmeyen id için boş liste.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### range_highlights_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_workbook.rs:453`.

```rust
fn range_highlights_json(&self, request_json: &str) -> PyResult<String>
```

Workbook / Range (şema tablosu). `snapshot_json`, `apply_json`, `restore_json` çıktısı `{document,can_undo,can_redo}`; restore girdisi yalnız Document. Menu bilinmeyen id için boş liste.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### new

Kaynak: `rust/datenburg_accel/src/carbon_plot_workbook.rs:460`.

```rust
fn new() -> Self
```

Python annotation: `#[new]`.

Workbook / Range (şema tablosu). `snapshot_json`, `apply_json`, `restore_json` çıktısı `{document,can_undo,can_redo}`; restore girdisi yalnız Document. Menu bilinmeyen id için boş liste.

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### snapshot_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_workbook.rs:466`.

```rust
fn snapshot_json(&self) -> PyResult<String>
```

Workbook / Range (şema tablosu). `snapshot_json`, `apply_json`, `restore_json` çıktısı `{document,can_undo,can_redo}`; restore girdisi yalnız Document. Menu bilinmeyen id için boş liste.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### apply_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_workbook.rs:480`.

```rust
fn apply_json(&mut self, action_json: &str) -> PyResult<String>
```

Workbook / Range (şema tablosu). `snapshot_json`, `apply_json`, `restore_json` çıktısı `{document,can_undo,can_redo}`; restore girdisi yalnız Document. Menu bilinmeyen id için boş liste.

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### restore_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_workbook.rs:487`.

```rust
fn restore_json(&mut self, document_json: &str) -> PyResult<String>
```

Workbook / Range (şema tablosu). `snapshot_json`, `apply_json`, `restore_json` çıktısı `{document,can_undo,can_redo}`; restore girdisi yalnız Document. Menu bilinmeyen id için boş liste.

Hata davranışı: Doğrudan ValueError: `Invalid worksheet document.`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

## CarbonPlotScene3D

### new

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1184`.

```rust
fn new(input_json: &str) -> PyResult<Self>
```

Python annotation: `#[new]`.

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### camera_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1187`.

```rust
fn camera_json(&self) -> String
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### depth_ready

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1191`.

```rust
fn depth_ready(&self) -> bool
```

Python annotation: `#[getter]`.

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

### ensure_frame

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1194`.

```rust
fn ensure_frame(
        &mut self,
        py: Python<'_>,
        camera_json: &str,
        width: usize,
        height: usize,
        style_json: &str,
    ) -> PyResult<()>
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### labels_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1210`.

```rust
fn labels_json(&mut self, labels_json: &str) -> PyResult<()>
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### gpu_camera_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1220`.

```rust
fn gpu_camera_json(&mut self, camera_json: &str) -> PyResult<()>
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### navigate_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1227`.

```rust
fn navigate_json(&mut self, action: &str, dx: f64, dy: f64) -> PyResult<String>
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: Doğrudan ValueError: `Invalid 3D navigation delta`; `Unknown 3D navigation command`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### frame_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1274`.

```rust
fn frame_json(
        &mut self,
        py: Python<'_>,
        camera_json: &str,
        width: usize,
        height: usize,
        style_json: &str,
        vector: bool,
    ) -> PyResult<String>
```

Python annotation: `#[pyo3(signature=(camera_json,width,height,style_json,vector=false))]`.

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir.

### raster_frame

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1322`.

```rust
fn raster_frame<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>>
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: Doğrudan ValueError: `Prepare a 3D frame first`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir. Hazır frame gerekir; depth/raster tembel hazırlanır.

### pick_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1365`.

```rust
fn pick_json(&self, x: f64, y: f64, radius: f64) -> PyResult<String>
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: Doğrudan ValueError: `Prepare a 3D frame first`; `Invalid 3D pick`. JSON/delege validasyonu ve transport hataları yukarıdaki kurallarla iletilir. Hazır frame gerekir; viewport dışı/no hit JSON null; negatif/nonfinite radius ValueError.

### statistics_json

Kaynak: `rust/datenburg_accel/src/carbon_plot_3d.rs:1444`.

```rust
fn statistics_json(&self) -> String
```

Scene Input / Camera / Style / ViewState ve Frame/Pick/GPU alanları (şema bölümü). Raster bytes RGBA width×height×4; plan çıktısı (width,height,ratio).

Hata davranışı: PyResult yok; domain exception dönüşü yok. Python argüman dönüşüm hataları geçerlidir.

## JSON alan sözlüğü (mevcut DTO’lar)

Bu tablolar kaynak serde tiplerinden alan adı/türünü korur; yeni JSON şeması tasarlanmaz. `Option<T>` JSON null veya T, `Vec<T>` array, map JSON object; `Value` opak JSON. `serde(skip)` alanları transport dışıdır. Varsayılanlar ve unknown-field davranışı başlık altındaki serde annotation’larında gösterilir; bir alanın tabloda olması onun her çağrıda zorunlu olduğu anlamına gelmez.

### carbon_plot.rs / AnalyzeRequest

Kaynak satır 7; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `manual_series` | `Option<Vec<ManualSeries>>` `#[serde(default)]` |
| `sheet_cells` | `HashMap<String, Vec<Vec<String>>>` `#[serde(default)]` |
| `cells` | `Vec<Vec<String>>` `#[serde(default)]` |
| `selected_range` | `Option<[usize; 4]>` `#[serde(default)]` |
| `exclude_totals` | `bool` `#[serde(default = "default_exclude_totals")]` |
| `block_index` | `usize` `#[serde(default)]` |
| `header_mode` | `String` `#[serde(default = "default_auto")]` |
| `orientation` | `String` `#[serde(default = "default_orientation")]` |
| `x_mode` | `String` `#[serde(default = "default_auto")]` |
| `normalization` | `String` `#[serde(default = "default_raw")]` |
| `disabled_series` | `Vec<String>` `#[serde(default)]` |
| `smooth_samples` | `usize` `#[serde(default = "default_smooth_samples")]` |
| `lang` | `String` `#[serde(default = "default_lang")]` |

### carbon_plot.rs / ManualSeries

Kaynak satır 37; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `id` | `Option<String>` `#[serde(default, skip_serializing_if = "Option::is_none")]` |
| `name` | `String`  |
| `x_source` | `String` `#[serde(default)]` |
| `x_sheet` | `Option<String>` `#[serde(default)]` |
| `y_sheet` | `Option<String>` `#[serde(default)]` |
| `x_range` | `Option<[usize; 4]>` `#[serde(default)]` |
| `y_range` | `Option<[usize; 4]>` `#[serde(default)]` |
| `pivot` | `Option<PivotSeries>` `#[serde(default, skip_serializing_if = "Option::is_none")]` |

### carbon_plot.rs / PivotSeries

Kaynak satır 59; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `selected_range` | `Option<[usize; 4]>`  |
| `block_index` | `usize`  |
| `header_mode` | `String`  |
| `orientation` | `String`  |
| `x_mode` | `String`  |
| `exclude_totals` | `bool`  |
| `source_index` | `usize`  |

### carbon_plot.rs / BlockSummary

Kaynak satır 397; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `index` | `usize`  |
| `label` | `String`  |
| `row_start` | `usize`  |
| `row_end` | `usize`  |
| `col_start` | `usize`  |
| `col_end` | `usize`  |

### carbon_plot.rs / ActiveBlockLayout

Kaynak satır 407; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `index` | `usize`  |
| `row_offset` | `usize`  |
| `col_offset` | `usize`  |
| `height` | `usize`  |
| `width` | `usize`  |
| `banner_row` | `Option<usize>`  |
| `header_row` | `Option<usize>`  |
| `data_start_row` | `usize`  |
| `label_col` | `usize`  |

### carbon_plot.rs / PlotPoint

Kaynak satır 420; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `x` | `f64`  |
| `y` | `f64`  |
| `raw_y` | `f64`  |
| `x_label` | `String`  |
| `col_index` | `usize`  |
| `share_pct` | `f64`  |

### carbon_plot.rs / SeriesOutput

Kaynak satır 430; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `name` | `String`  |
| `enabled` | `bool`  |
| `points` | `Vec<PlotPoint>`  |
| `smooth_points` | `Vec<[f64; 2]>`  |
| `min_y` | `Option<f64>`  |
| `max_y` | `Option<f64>`  |
| `sum_y` | `f64`  |

### carbon_plot.rs / HeatmapOutput

Kaynak satır 441; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `row_labels` | `Vec<String>`  |
| `col_labels` | `Vec<String>`  |
| `cells` | `Vec<Vec<Option<f64>>>`  |
| `raw_cells` | `Vec<Vec<Option<f64>>>`  |
| `min` | `f64`  |
| `max` | `f64`  |

### carbon_plot.rs / KpiOutput

Kaynak satır 451; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `total_series` | `usize`  |
| `active_series` | `usize`  |
| `point_count` | `usize`  |
| `min` | `Option<f64>`  |
| `max` | `Option<f64>`  |
| `mean` | `Option<f64>`  |
| `min_positive` | `Option<f64>`  |
| `non_positive_count` | `usize`  |

### carbon_plot.rs / AnalyzeResponse

Kaynak satır 463; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `excluded_total_rows` | `usize`  |
| `excluded_total_columns` | `usize`  |
| `ok` | `bool`  |
| `empty` | `bool`  |
| `message` | `String`  |
| `blocks` | `Vec<BlockSummary>`  |
| `active_block` | `Option<ActiveBlockLayout>`  |
| `banner` | `String`  |
| `corner` | `String`  |
| `x_is_numeric` | `bool`  |
| `x_unit` | `String`  |
| `x_prefix` | `String`  |
| `suggested_title` | `String`  |
| `suggested_x_label` | `String`  |
| `suggested_y_label` | `String`  |
| `x_categories` | `Vec<String>`  |
| `x_positions` | `Vec<f64>`  |
| `series` | `Vec<SeriesOutput>`  |
| `series_definitions` | `Vec<serde_json::Value>`  |
| `heatmap` | `HeatmapOutput`  |
| `kpi` | `KpiOutput`  |

### carbon_plot_layout.rs / HorizontalRange

Kaynak satır 11; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `sheet` | `String`  |
| `range` | `[usize; 4]`  |

### carbon_plot_layout.rs / SeriesBindings

Kaynak satır 34; `#[serde(default, deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `shared_x` | `Option<HorizontalRange>`  |
| `manual_series` | `Option<Vec<Value>>`  |

### carbon_plot_layout.rs / LegendPlacement

Kaynak satır 138; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `horizontal_anchor` | `String`  |
| `vertical_anchor` | `String`  |
| `horizontal_margin` | `f64`  |
| `vertical_margin` | `f64`  |

### carbon_plot_layout.rs / AxisTitlePosition

Kaynak satır 147; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `position` | `Option<[f64; 2]>`  |

### carbon_plot_layout.rs / Recipe

Kaynak satır 153; `#[serde(default, deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `legend_names` | `std::collections::BTreeMap<String, String>`  |
| `axis_label_positions` | `std::collections::BTreeMap<String, AxisTitlePosition>`  |
| `legend_order` | `Vec<String>`  |
| `legend_placement` | `Option<LegendPlacement>`  |
| `legend_size` | `Option<[f64; 2]>`  |
| `view_3d` | `Option<Value>`  |
| `annotations` | `AnnotationState`  |
| `sheet_id` | `String`  |
| `block_index` | `usize`  |
| `header_mode` | `String`  |
| `orientation` | `String`  |
| `x_mode` | `String`  |
| `normalization` | `String`  |
| `disabled_series` | `Vec<String>`  |
| `selected_range` | `Option<[usize; 4]>`  |
| `exclude_totals` | `bool`  |
| `manual_series` | `Option<Vec<Value>>`  |
| `shared_x` | `Option<HorizontalRange>`  |
| `chart_type` | `String`  |
| `palette` | `String`  |
| `theme` | `String`  |
| `log_x` | `bool`  |
| `log_y` | `bool`  |
| `log_y2` | `bool`  |
| `reverse_x` | `bool`  |
| `reverse_y` | `bool`  |
| `minor_ticks` | `bool`  |
| `log_superscript` | `bool`  |
| `y_break_mode` | `String`  |
| `y_break_start` | `Option<f64>`  |
| `y_break_end` | `Option<f64>`  |
| `y2_series` | `Vec<String>`  |
| `y2_title` | `String`  |
| `top_x_mode` | `String`  |
| `top_x_scale` | `f64`  |
| `top_x_offset` | `f64`  |
| `top_x_title` | `String`  |
| `replicate_mode` | `String`  |
| `error_display` | `String`  |
| `fit_mode` | `String`  |
| `show_fit_equation` | `bool`  |
| `contour_levels` | `usize`  |
| `surface_yaw` | `f64`  |
| `surface_pitch` | `f64`  |
| `show_labels` | `bool`  |
| `show_grid` | `bool`  |
| `x_title` | `String`  |
| `y_title` | `String`  |
| `view_bounds` | `Option<[f64; 4]>`  |

### carbon_plot_layout.rs / AnnotationState

Kaynak satır 263; `#[serde(default, deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `overlays` | `Vec<Value>`  |
| `scan_overlays` | `Vec<Value>`  |

### carbon_plot_layout.rs / Panel

Kaynak satır 423; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `id` | `String`  |
| `recipe` | `Recipe`  |

### carbon_plot_layout.rs / Grid

Kaynak satır 430; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `rows` | `usize`  |
| `columns` | `usize`  |

### carbon_plot_layout.rs / Document

Kaynak satır 437; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `version` | `u8`  |
| `enabled` | `bool`  |
| `active` | `String`  |
| `next_id` | `u64`  |
| `panels` | `Vec<Panel>`  |
| `grid` | `Option<Grid>` `#[serde(default)]` |

### carbon_plot_workbook.rs / Sheet

Kaynak satır 8; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `id` | `String`  |
| `name` | `String`  |
| `cells` | `Vec<Vec<String>>`  |
| `rows` | `usize`  |
| `columns` | `usize`  |
| `column_widths` | `BTreeMap<usize, i32>` `#[serde(default)]` |
| `row_heights` | `BTreeMap<usize, i32>` `#[serde(default)]` |
| `datasheet_state` | `Option<serde_json::Value>` `#[serde(default)]` |
| `undo` | `Vec<SheetContent>` `#[serde(skip)]` |
| `redo` | `Vec<SheetContent>` `#[serde(skip)]` |

### carbon_plot_workbook.rs / Document

Kaynak satır 51; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `sheets` | `Vec<Sheet>`  |
| `active` | `String`  |
| `next_id` | `usize`  |

### carbon_plot_workbook.rs / Action

Kaynak satır 59; `#[serde(tag = "action", rename_all = "snake_case")]`.

`action` tag, snake_case varyantları: add(name,cells=[]), select(id), rename(name,id=null), replace(cells), spreadsheet(id,cells,state,rows,columns,column_widths=[],row_heights=[]), remove(id), grow(rows,columns), dimensions(columns,rows,row_count), undo, redo.

### carbon_plot_workbook.rs / RangeSeries

Kaynak satır 317; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `name` | `String` `#[serde(default)]` |
| `x_range` | `Option<[usize; 4]>`  |
| `y_range` | `Option<[usize; 4]>`  |
| `x_sheet` | `Option<String>`  |
| `y_sheet` | `Option<String>`  |

### carbon_plot_workbook.rs / RangeDraft

Kaynak satır 327; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `series` | `RangeSeries` `#[serde(flatten)]` |
| `index` | `Option<usize>`  |

### carbon_plot_workbook.rs / RangeRequest

Kaynak satır 334; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `series` | `Vec<RangeSeries>` `#[serde(default)]` |
| `draft` | `Option<RangeDraft>`  |

### carbon_plot_workbook.rs / RangeMarker

Kaynak satır 341; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `name` | `String`  |
| `series_index` | `usize`  |
| `axis` | `&'static str`  |
| `sheet_id` | `String`  |
| `bounds` | `[usize; 4]`  |
| `color` | `&'static str`  |
| `fill_alpha` | `u8`  |
| `border_width` | `f64`  |
| `draft` | `bool`  |
| `overlap` | `usize`  |

### carbon_plot_3d.rs / Input

Kaynak satır 166; `#[serde(default, deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `series` | `Vec<Series>`  |
| `matrix` | `Vec<Vec<Option<f64>>>`  |
| `x_labels` | `Vec<String>`  |
| `y_labels` | `Vec<String>`  |
| `labels` | `[String; 3]`  |
| `mode` | `String`  |
| `log_axes` | `[bool; 3]`  |
| `limits` | `Option<[[f64; 2]; 3]>`  |
| `camera` | `Option<Camera>`  |

### carbon_plot_3d.rs / Series

Kaynak satır 157; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `id` | `String` `#[serde(default)]` |
| `name` | `String` `#[serde(default)]` |
| `points` | `Vec<Option<V3>>`  |

### carbon_plot_3d.rs / Camera

Kaynak satır 87; `#[serde(default, deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `yaw` | `f64`  |
| `pitch` | `f64`  |
| `zoom` | `f64`  |
| `pan` | `[f64; 2]`  |
| `projection` | `String`  |
| `fov` | `f64`  |
| `distance` | `f64`  |
| `equal_scale` | `bool`  |

### carbon_plot_3d.rs / Style

Kaynak satır 202; `#[serde(default, deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `mode` | `String`  |
| `palette` | `Vec<[u8; 3]>`  |
| `colors` | `Vec<[u8; 4]>`  |
| `widths` | `Vec<f64>`  |
| `sizes` | `Vec<f64>`  |
| `shapes` | `Vec<String>`  |
| `dashes` | `Vec<Option<[f64; 2]>>`  |
| `pattern_colors` | `Vec<Vec<[u8; 4]>>`  |
| `smooth` | `bool`  |
| `grid` | `bool`  |
| `minor_grid` | `bool`  |
| `grid_color` | `[u8; 4]`  |
| `subgrid_color` | `[u8; 4]`  |
| `grid_counts` | `[usize; 3]`  |
| `subdivisions` | `[usize; 3]`  |
| `antialias` | `bool`  |
| `pixel_ratio` | `f64`  |
| `viewport` | `Option<[f64; 4]>`  |
| `grid_config` | `Option<Value>`  |
| `minor_labels` | `bool`  |

### carbon_plot_3d.rs / ViewState

Kaynak satır 30; `#[serde(deny_unknown_fields)]`.

| Alan | Kaynak türü / serde |
|---|---|
| `camera` | `Camera`  |
| `material` | `Option<String>`  |
| `lighting` | `bool`  |

### carbon_plot_coordinates.rs / Projection

Kaynak satır 14; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `rect` | `[f64; 4]`  |
| `domain` | `[f64; 4]`  |
| `log_x` | `bool` `#[serde(default)]` |
| `log_y` | `bool` `#[serde(default)]` |
| `reverse_x` | `bool` `#[serde(default)]` |
| `reverse_y` | `bool` `#[serde(default)]` |
| `y_break` | `Option<Break>` `#[serde(default)]` |

### carbon_plot_coordinates.rs / Break

Kaynak satır 30; struct düzeyinde serde annotation yok.

| Alan | Kaynak türü / serde |
|---|---|
| `start` | `f64`  |
| `end` | `f64`  |
| `lower_fraction` | `f64`  |
| `gap_fraction` | `f64`  |

## Dinamik JSON ve binary örnek alanları

Aşağıdaki örnekler alan/tür açıklamasıdır; eksik config varsayılanı uydurmaz ve yeni golden değildir. Tam PlotConfig/default/host alanları kayıpsız taşınır.

```json
{"config":{"plot_type":0},"entries":[{"id":"sample","name":"Sample","x":[0,1],"y":[1,null],"style":{"color":"#2563EB","width":2,"marker":{"shape":"circle","size":7}}}]}
```
Main request ek alanları: z, x_err/y_err, kind="band", y_min/y_max, camera=[yaw,pitch]. Çıktı: `{supported:bool,result:{analysis:object,recipe:object,main_scene:object,plot_edit:{config:object,series:array}}}`; main_scene paths (series/points/role), fills, markers, bounds, axis_powers, native_points, geometry_revision ve legend_style içerir. Nokta null gap’leri köprülenmez.
Screen key girdisi width/height/dpr/opaque ve host render state içerir; opaque=false, geçersiz boyut veya >16000000 pixel bütçesi için None. data_layer=true legend/axis preview alanlarını anahtardan ayıklar.

```json
{"matrix":[[1,2],[3,4]],"labels":["X (m)","Y (s)","Z (K)"],"mode":"surface"}
{"yaw":-38,"pitch":28,"zoom":1,"pan":[0,0],"projection":"orthographic","fov":35,"distance":3,"equal_scale":false}
```
Camera varsayılanı üstteki örnektir. zoom=[0.05,40], |pitch|≤90, |pan|≤20, fov=[10,100], distance=[1.5,100], finite; projection orthographic/perspective. CPU/GPU mode: surface/surface_wire/wireframe/hidden_line/points/lines/line_points.
Frame: `{rect:[number;4],axes:array,grid:array,samples:[{point:[number;4],xyz:[number;3],series:int,source_index:int}],triangles:[{points:array,colors:array}],lines:array,limits:[[number;2];3],log_axes:[bool;3],point_count:int,triangle_count:int,generation:int,series_names:[string],mode:string}`. vector=false samples en fazla 4096; retained kaynakta azaltma yok; vector=true tam sample/face/line listesi.
Pick JSON: null veya point için kind/xyz/series/series_id/source_index/point/interpolated=false; surface için kind/xyz/series/source_indices/point/interpolated=true. Statistics: points/triangles/segments/frame_generation/limits.
GPU metadata: version=1, vertices, byteLength, offsets={positions,colors,raw,identities,triangles,lines,normals}, triangleIndices, lineIndices, mode, labels, names, ticks=[[{position,label}]], palette, lighting, pointSize, limits, logAxes. Binary little endian SoA sırası: positions f32×3, colors f32×3, raw f64×3, identities u32×2, triangle u32 indices, line u32 indices, normals f32×3. Toplam 68×vertices + 4×triangleIndices + 4×lineIndices; raw offset 8’e hizalı. Raw f64/id/topoloji korunur; GPU sunum koordinatları f32’dir.
GPU geçersiz palet (<2), mode, unknown Style alanı, alpha≠255, dash/pattern, circle dışı shape, eşit olmayan veya [0,100] dışı size ve u32/f32 aralığı ValueError; CPU fallback host kararıdır.

Axis request: series (name/enabled/points), x_is_numeric, x_unit, x_positions, x_categories, lang, chart_type; log_x/y/y2, reverse_x/y, minor_ticks, log_superscript, y_break_mode/start/end, y2_series/title, top_x_mode/scale/offset/title, nice_x_ticks. Çıktı alanları aşağıdaki statik alan izinde verilmiştir. Uyuşmayan sıcaklık birimi plan note/disabled alanlarıyla ifade edilebilir; otomatik Kelvin varsayılmaz.
Science request: series, heatmap, chart_type, x_is_numeric/x_unit, log_x/y, reverse_x/y, replicate_mode, fit_mode, y2_series, contour_levels, surface_yaw/pitch, lang. Fit çıktısında series_index/series_name, equation, r2, params ve points bulunur; fiziksel fit başarısızlığı fit_notes olarak korunur. Üst düzey surface alanının gerçek adı surface_3d’dir.
Workbook snapshot `{document:{sheets:[Sheet],active:string,next_id:int},can_undo:bool,can_redo:bool}`. Restore bu zarfı değil iç document’i alır; undo/redo serileşmez. range_highlights_json → RangeMarker array. Layout Document ayrı bir tiptir; workbook Document ile karıştırılmaz.
Layout yeni panel limiti 8; rows/columns 1..8. Restore doğrulamadan sonra atar. assign/arrange candidate clone üzerinde doğrulanır; arrange expected eşleşmezse stale-state ValueError. Recipe/annotations unknown alanları reddeder; Plot Edit config/series opak alanları kaybetmez.

## CarbonPlotPoints (ek capability değildir)

`#[pyclass(frozen,module="datenburg_accel")]`; Layout native_points çıktısında lazy sequence. `__len__ -> usize`; `__getitem__(index veya slice) -> Python nokta veya liste`. Negatif indeks ve slice protokolü Python adaptöründe; sınır dışı indeks IndexError. Owned kaynak lifetime/kimlik ve tam çözünürlük korunur; ayrı add_class/capability kaydı yoktur.

## Aşama 2: uygulanmış sınır yüzeyi

Yukarıdaki Aşama 1 host/Python sözleşmesi değişmez. Hedef saf API taslağındaki birim ve havuz sınırının bu aşamada gerçekleşen bölümü:

- `numeric::{compensated, mean, lerp}` orijinal Iterator imzalarını korur.
- `distribution::percentile(&[f64], f64) -> f64` sıralı ve boş olmayan dilim ister; boş dilim kaynak gibi panic üretir. `geometry_json(&[f64], bool, usize) -> Result<serde_json::Value, Error>` nonfinite gözlemleri dışlar, geometri ve gap null'larını korur; KDE 100 nokta.
- `units::UnitResolver: Send + Sync` içindeki `temperature_affine(&self, &str) -> Result<KelvinAffine, Error>` hostun alias/boyut kontrolü sınırıdır. Bilinmeyen birim veya başka boyut açık hatadır. `KelvinAffine::new(scale, offset)` geçerliliği denetler, `to_kelvin` affine dönüşümü uygular; core katalog içermez.
- `executor::Executor::{new(workers), with_available_workers(), from_pool(Arc<rayon::ThreadPool>)}` ortak Result döndürür; havuz en çok 8 worker. `install` generic operasyon, `worker_count` etkin sayı, `pool` paylaşılan handle sunar. Sıralı reduction semantiğini korumak çağıran kernel'in sorumluluğudur.
- Ortak `Error` std::error::Error/Display uygular; birim, affine, worker sayısı, havuz kuruluşu ve distribution hatalarını ayırır. Distribution hata metni kaynakla aynıdır.

LayoutCore, Scene3D, WorkbookCore ve Services bu aşamada uygulanmadı. `forbid(unsafe_code)` etkin; Python/NumPy/Qt/windows bağımlılığı yoktur.

## Aşama 3a: uygulanmış saf modüller

`coordinates::{Projection, Break, new_identity, series_identity}`, `labels::layout`,
`picking::PickIndex::{new,pick}`, `navigation::{box_bounds,carbon_plot_box_zoom}`
public Rust API'dir. Projection alanları/serde varsayılanları, kimlik JSON alanları,
etiket sırası, pick tuple/None ve navigasyon axis-space davranışı aynıdır.
`Projection::validate` ve iki navigasyon girişi `Result<_, Error>` döndürür;
`Error::Coordinates(String)` Display ile eski hata metnini aynen taşır.
JSON box-zoom ayrıştırma hatası `Invalid CarbonPlot projection: {serde error}`
olarak korunur. Hata üretmeyen `map/layout/new/pick` önceki Option/Vec dönüşlerini
korur; yeni validasyon veya hata davranışı eklenmez.

`paint::{carbon_plot_heatmap_pick_cells,heatmap_colors,mapped,marker_points,pick,
stamp_markers,DENSE_STAMP_MIN_MARKERS}` saf API'dir. Heatmap girişinde GIL/detach
yoktur; kernel borrowed Rust dilimleri alır. Premultiplied ARGB32 little-endian
stamp mevcut byte biçimini korur ve Qt nesnesi/codec kullanmaz.
`clipped_points` kaynak sıralı `Vec<Option<[f64;2]>>`, `path_elements` ise
`(Vec<(i32,[f64;2])>,usize)` döndürür: 0 move, 1 line; ikinci değer son move
indeksidir. Bu değerler QDataStream byte'larına çevrilmez. Gap, duplicate ve tek
noktalı move birleştirme hesabı korunmuştur. Eski Qt byte API'si ayrı adaptöre ertelendi.
PickIndex request'in değişmez kaynak geometrisine bağlıdır; source değiştiğinde
host indeksi yeniden kurmalıdır. Layout cache sahibi henüz taşınmadı.

## Aşama 3b: uygulanmış analiz/eksen/ana grafik API'si

`analysis::carbon_plot_analyze_json(&str) -> Result<String, Error>` artık
PyO3'süz, layout tarafından doğrudan çağrılabilen saf giriş noktasıdır.
`carbon_plot_parse_text_json(&str) -> Result<String, Error>` ve
`parse_clipboard_text(&str) -> Vec<Vec<String>>`, `range_text` de public'tir.
JSON serde alanları/default'lar, çıktı string sırası ve
`Invalid CarbonPlot request JSON: {err}` prefix'i aynıdır. Domain ok/empty/message
sonuçları exception'a çevrilmez; `Error::Analysis(String)` Display metni taşır.

`axes::compute_axis_plan(&Value, &dyn UnitResolver) -> Result<Value, Error>`
birim sağlayıcısını açıkça alır. Sağlayıcının affine scale/offset değerleri
kaynaktaki hesap sırasıyla kullanılır. Birim hatası önceki gibi
`top_x.unit_error` string'ine yazılır; plan hatası haline getirilmez.
Katalog adaptörü eski hata metnini kendi Error Display sonucunda korumalıdır.
Boş birimi Kelvin sayma politikası da hosta aittir; core varsayım eklemez.
`main_grid_ticks`, `main_tick_label`, `nice_ticks_with_step`,
`shared_origin_labels`, `YBreakPlan` saf public yüzeylerdir.

`main_plot::{prepare,prepare_render,rename_series}` fallible public girişleri
`Result<_, Error>` döndürür; `Error::MainPlot(String)` eski metni korur.
`prepare_render` `(Value, MainPaths)` döndürür; MainPaths tam kaynak/gap
geometrisidir. `axis_titles`, `legend_style`, `restyle_markers`, `reframe`
önceki infallible davranışlarını korur. Numeric/distribution çağrıları Aşama 2
modüllerine bağlıdır. `Error::Axes(String)` diğer axis plan hatalarını taşır.
İç String kernel'leri private kalır; hata politikası veya yeni validation yoktur.

PyO3 exception/GIL girişleri Datenburg hostunda kalır; bu aşama Python
adaptörünü kurmaz ve kaynak host çağrılarını değiştirmez.

## Aşama 3c-1: uygulanmış saf 3D API'si

`scene3d::Scene3D::{new,from_json}(&str) -> Result<Scene3D, String>` owned
f64 sahneyi kurar. `with_executor(&str, Executor)` hostun paylaşılan bounded
havuzunu alır; varsayılan constructor Aşama 2 available-workers politikasını
kullanır. `Camera`, `validate_view(Value)` ve `raster_plan(...)` public'tir.
Scene3D Python nesnesi, GIL veya Qt verisi saklamaz.

`camera_json`, `depth_ready`, `ensure_frame`, `labels_json`, `gpu_camera_json`,
`navigate_json`, `frame_json`, `pick_json`, `statistics_json` eski isim, argüman
sırası ve JSON alanlarını korur; Python token argümanları kaldırılmıştır.
`frame_json(..., vector: bool)` için Rust çağrısı bool'u açıkça verir.
`raster_frame(&mut self) -> Result<Vec<u8>, String>` cache'teki RGBA'yı owned
byte olarak döndürür. `gpu3d::payload(&Scene3D, &str)` aynı metadata string'i
ve binary düzenle `Result<(String, Vec<u8>), String>` döndürür.
String domain/serde hata metinleri aynıdır; Python exception eşlemesi gelecekteki
adaptöre aittir. PyO3 CarbonPlotScene3D wrapper'ı core'a taşınmamıştır.

Band sayısı eşik altında 1, üstünde `executor.worker_count()*2` kalır;
indexed collect, primitive ve satır sırası korunur. 1/2/4/8 worker ve frozen
golden doğrulama kapsamı STAGE3C1_VALIDATION.md'dedir. GPU viewer, Qt export
ve Datenburg facade entegrasyonu bu saf API'nin parçası değildir.

## Hedef Rust imzaları — uygulanmış Aşama 3d

`Result<T> = std::result::Result<T, String>`. Public modeller
`carbonplot_core::layout::LayoutCore` ve `workbook::WorkbookCore`'dur.
Hata string'leri özgün wrapper metinleridir; Python exception sınıfı/GIL
gelecekteki adaptöre aittir. Aşağıdaki gövdesiz imzalar mevcut uygulamadan
alınmıştır; kendi başına derlenen bir Rust programı değildir.

```rust
impl LayoutCore {
    pub fn new() -> Self;
    pub fn panel_limit(&self) -> usize;
    pub fn grid_shape(&self) -> (usize, usize);
    pub fn placements(&self) -> Vec<(String, usize, usize)>;
    pub fn set_grid(&mut self, rows: usize, columns: usize) -> Result<String>;
    pub fn set_rows(&mut self, rows: usize) -> Result<String>;
    pub fn set_columns(&mut self, columns: usize) -> Result<String>;
    pub fn snapshot_json(&self) -> Result<String>;
    pub fn workspace_snapshot_json(&self, analysis_json: &str) -> Result<String>;
    pub fn save_active_json(&mut self, recipe_json: &str) -> Result<String>;
    pub fn set_enabled(&mut self, enabled: bool) -> Result<String>;
    pub fn add_panel(&mut self) -> Result<String>;
    pub fn select_panel(&mut self, id: &str) -> Result<String>;
    pub fn remove_panel(&mut self, id: &str) -> Result<String>;
    pub fn swap_panels(&mut self, source: &str, target: &str) -> Result<String>;
    pub fn assign_series_json(&mut self, request_json: &str) -> Result<String>;
    pub fn arrange_series_json(&mut self, request_json: &str) -> Result<String>;
    pub fn restore_json(&mut self, document_json: &str) -> Result<String>;
    pub fn validate_3d_state_json(&self, state_json: &str) -> Result<String>;
    pub fn create_scene_3d(&self, input_json: &str) -> Result<crate::scene3d::Scene3D>;
    pub fn scene_3d_raster_plan( &self, width: f64, height: f64, dpr: f64, export_scale: f64, antialias: bool, interacting: bool, ) -> Result<(usize, usize, f64)>;
    pub fn set_annotations_json(&mut self, panel: &str, annotations_json: &str) -> Result<String>;
    pub fn object_identity(&self) -> String;
    pub fn coordinate_map_json( &self, projection_json: &str, points_json: &str, from_screen: bool, ) -> Result<String>;
    pub fn series_identity_json(&self, graph: &str, series_json: &str) -> Result<String>;
    pub fn main_plot_screen_key( &self, state_json: &str, data_layer: bool, ) -> Result<Option<String>>;
    pub fn main_plot_grid( &self, axis: &str, minimum: f64, maximum: f64, width: f64, height: f64, ) -> Result<(Vec<f64>, Vec<f64>)>;
    pub fn main_plot_shared_origin_labels(&self, x: [f64; 4], y: [f64; 4]) -> bool;
    pub fn main_plot_tick_label(&self, value: f64, axis: &str) -> Result<String>;
    pub fn main_plot_snapshot_json(&mut self, request_json: &str) -> Result<String>;
    pub fn main_plot_view_json(&mut self, camera_json: &str) -> Result<String>;
    pub fn main_plot_style_json( &mut self, config_json: &str, styles_json: &str, names: Option<Vec<String>>, ) -> Result<String>;
    pub fn presentation_profile_json(&self, theme: &str) -> String;
    pub fn axis_plan_json( &self, request_json: &str, units: &dyn crate::units::UnitResolver, ) -> Result<String>;
    pub fn legend_row_height(&self, font_height: f64) -> Result<f64>;
    pub fn legend_drag_delta(&self, delta: [f64; 2], dpr: f64) -> Result<(f64, f64)>;
    pub fn legend_size( &self, requested: [f64; 2], viewport: [f64; 2], minimum: [f64; 2], ) -> Result<(f64, f64)>;
    pub fn legend_keys_json(&self, definitions_json: &str) -> Result<Vec<String>>;
    pub fn legend_order( &self, keys: Vec<String>, order: Vec<String>, selected: Option<Vec<String>>, first: bool, ) -> Result<Vec<String>>;
    pub fn science_plan_json( &self, request_json: &str, units: &dyn crate::units::UnitResolver, ) -> Result<String>;
    pub fn series_bindings_json(&self, state_json: &str, action_json: &str) -> Result<String>;
    pub fn plot_edit_config_json( &self, snapshot_json: &str, defaults_json: &str, ) -> Result<String>;
    pub fn apply_plot_edit_json( &self, snapshot_json: &str, config_json: &str, series_json: &str, ) -> Result<String>;
    pub fn plot_edit_zero_bounds( &self, mut bounds: [f64; 4], config_json: &str, numeric_x: bool, log_x: bool, log_y: bool, ) -> Result<[f64; 4]>;
    pub fn plot_edit_ticks_json( &self, minimum: f64, maximum: f64, step: f64, subdivisions: usize, ) -> String;
    pub fn plot_edit_range_json( &self, snapshot_json: &str, axis: &str, range_json: &str, automatic_json: &str, reset: bool, ) -> Result<String>;
    pub fn main_plot_style( &mut self, config: Value, styles: Value, names: Option<Vec<String>>, ) -> Result<Value>;
    pub fn main_plot_snapshot(&mut self, request: Value) -> Result<Value>;
    pub fn main_plot_render_snapshot(&mut self, request: Value) -> Result<Value>;
    pub fn main_request(&self) -> Option<&Value>;
    pub fn main_result(&self) -> Option<&Value>;
    pub fn main_paths(&self) -> &crate::main_plot::MainPaths;
    pub fn main_plot_pick( &self, domain: [f64; 4], plot: [f64; 4], position: [f64; 2], radius: f64, ) -> Result<Option<(usize, usize, f64, f64, f64, f64)>>;
    pub fn label_layout( &self, markers: Vec<[f64; 2]>, candidates: Vec<(f64, f64, String, f64)>, plot: [f64; 4], ) -> Vec<(usize, [f64; 4])>;
    pub fn main_plot_markers( &self, series: usize, domain: [f64; 4], plot: [f64; 4], clip_margin: Option<f64>, ) -> Result<(String, Vec<f64>)>;
    pub fn main_native_path(&self, index: usize) -> Result<&[Option<[f64; 2]>]>;
    pub fn main_plot_path( &self, index: usize, domain: [f64; 4], plot: [f64; 4], clip_margin: Option<f64>, ) -> Result<(Vec<(i32, [f64; 2])>, usize)>;
    pub fn main_plot_marker_stamp( &self, series: usize, domain: [f64; 4], plot: [f64; 4], margin: f64, sprite: &[u8], sprite_size: [usize; 2], anchor: [f64; 2], size: [usize; 2], dpr: f64, ) -> Result<Option<Vec<u8>>>;
}
```

```rust
impl WorkbookCore {
    pub fn sheet_tab_commands(&self, id: &str) -> Vec<(String, bool)>;
    pub fn range_highlights_json(&self, request_json: &str) -> Result<String>;
    pub fn new() -> Self;
    pub fn snapshot_json(&self) -> Result<String>;
    pub fn apply_json(&mut self, action_json: &str) -> Result<String>;
    pub fn restore_json(&mut self, document_json: &str) -> Result<String>;
}
```

`layout::points::OwnedPoints::from_entry(&Value) -> OwnedPoints`, `len()`,
`is_empty()` ve `get(usize) -> Option<Value>` kaynak/gap indeksleri ve row
identity verisini sahiplenir. Geçerli get eski point metadata JSON alanlarını
verir. Wrapper negatif indeks/slice normalizasyonunu ve sınır dışı için
`IndexError("Point index out of range")` eşlemesini üstlenir.

`presentation::presentation_profile(theme: &str) -> Value` publication profilini
aynı alan/sıra/değerlerle sunar; diğer temalar boş nesnedir. Eski Python
`presentation_profile_json("sidebar")` sonucu wrapper'daki UI tokenlarından
gelecektir; sidebar widget politikası core'a alınmamıştır.

Eski Python isimleri, argüman sırası, default'lar ve getter'lar yukarıdaki
kaynak imzalarıyla birebir korunacaktır. Rust açık Option/bool ve owned Value
alır. Axes/science için wrapper host UnitResolver'ını ilave argüman verir.
3D oluşturma/validate/raster plan mevcut scene3d modülüne delege edilir.

| Eski Python/Qt yüzeyi | Gelecekteki adaptörün core yönlendirmesi |
|---|---|
| main_plot_snapshot / render_snapshot | from_python → aynı adlı Value girişi → to_python/to_python_render; lazy points native_points=true sonucunda hostta eklenir |
| main_plot_style | Value config/styles + names; native dalının JSON style yolundan farklı davranışı korunmuştur |
| main_transport_conversions / main_input_digest / main_points | Host alanları; fingerprint önce kontrol edilir, conversion sayacı wrapping artar; JSON/style/view girişinde digest temizlenir; Python points nesne ömrü/reuse'u hostta |
| main_plot_path | Nötr (path elements,last_move) → ayrı QPainterPath codec |
| main_plot_tiles | main_native_path/main_paths tam gap'li kaynak → ayrı Qt tiles codec; No native path metni korunur |
| main_plot_markers | (shape, flat xy Vec<f64>) → NumPy N×2 |
| main_plot_marker_picture | main_request + paint::marker_points → ayrı QPIC codec; özgün clip/fallback hostta |
| main_plot_marker_stamp | Owned premultiplied ARGB32 little-endian Vec<u8> → PyBytes; iki 100000 eşiği korunur |
| sheet_tab_menu(id,language) | sheet_tab_commands(id) + özgün EN/TR/DE etiketleri; bilinmeyen id boş; son sheet close=false |
| plot_publication_profile.rs:135 ters çağrısı | carbonplot_core::presentation::presentation_profile("publication")["plot_edit"]; Datenburg çağrı noktası bu aşamada değiştirilmedi |

Layout Document `version=1`, legacy grid default ve tüm Recipe alanları
korunur. Workbook restore girdisi yalnız Document, çıktısı
`{document,can_undo,can_redo}`; history serileştirilmez. `datasheet_state`
`Option<Value>` hostun sürümlü payload'ını kayıpsız taşır. Core payload version
alanını yorumlamaz; Workbook Document şemasına yeni version alanı eklemez.
Restore parse/validate tamamlanmadan commit etmez; assign/arrange başarılı
clone adayını tek seferde atar. Main style/view için genel atomiklik vaadi
yoktur; kaynak validasyonuna yeni kısıt eklenmemiştir.

## Dinamik alanların kaynak izi

Aşağıdaki listeler üretim bölümünden statik çıkarılmış alan adlarıdır; tamamı zorunlu veya aynı nesne düzeyinde değildir. Üstteki örnek ve serde tablolarıyla birlikte okunur. Unknown host config alanlarını düşürmek için whitelist olarak kullanılmaz.

### carbon_plot_axes.rs

Okunan/yazılan alanlar: `chart_type`, `col_index`, `err_high`, `err_low`, `grid_proportional`, `lang`, `log_x`, `log_y`, `log_y2`, `minor_ticks`, `name`, `nice_x_ticks`, `points`, `reverse_x`, `reverse_y`, `series`, `top_x_mode`, `top_x_title`, `x`, `x_categories`, `x_is_numeric`, `x_positions`, `x_unit`, `y`, `y2_series`, `y2_title`, `y_break_end`, `y_break_mode`, `y_break_start`.

JSON nesne anahtarları: `active`, `auto_bounds`, `coord`, `domain`, `end`, `gap_fraction`, `label`, `lower_fraction`, `minor_ticks`, `mode`, `norm`, `note`, `omitted_nonpositive`, `reverse_x`, `reverse_y`, `segment`, `series`, `start`, `ticks`, `top_x`, `unit_error`, `upper_fraction`, `use_log`, `use_log_x`, `use_log_y`, `value`, `x`, `x_domain`, `x_minor_ticks`, `x_ticks`, `y`, `y2`, `y_break`, `y_domain`, `y_minor_ticks`, `y_ticks`.

### carbon_plot_science.rs

Okunan/yazılan alanlar: `cells`, `chart_type`, `col_index`, `col_labels`, `contour_levels`, `fit_mode`, `lang`, `log_x`, `log_y`, `name`, `points`, `raw_cells`, `raw_y`, `replicate_mode`, `reverse_x`, `reverse_y`, `row_labels`, `series`, `series_index`, `series_name`, `share_pct`, `x`, `x_is_numeric`, `x_label`, `x_unit`, `y`, `y2_series`.

JSON nesne anahtarları: `A`, `A1`, `A2`, `Ea_kJ_mol`, `a`, `active`, `anchor`, `b`, `back_walls`, `band_edges`, `band_indices`, `c`, `celsius_converted`, `ci95`, `col_index`, `col_label`, `col_labels`, `contour`, `d`, `display_name`, `dx`, `effective_series`, `effective_y2_series`, `enabled`, `equation`, `err`, `err_high`, `err_low`, `fit_notes`, `fits`, `front_axes`, `grouped_count`, `is_major`, `is_replicate_group`, `knot_values`, `label`, `label_anchor`, `level_index`, `levels_count`, `lines`, `max_n`, `max_y`, `member_names`, `min_y`, `mode`, `model`, `n`, `name`, `norm`, `norm_t`, `note`, `nx`, `ny`, `out`, `params`, `pitch_deg`, `points`, `polylines`, `pos`, `proj_bounds`, `pts`, `quads`, `r2`, `raw_val`, `raw_y`, `replicate`, `rmse`, `row_label`, `row_labels`, `sd`, `se`, `shade`, `share_pct`, `slope_1_over_T`, `smooth_lower`, `smooth_points`, `smooth_upper`, `surface_3d`, `t`, `use_log`, `v_max`, `v_min`, `val`, `valid`, `value`, `vertices`, `wall_grid`, `x`, `x0`, `x_label`, `x_min`, `x_ticks`, `y`, `y_at_xmin`, `y_ticks`, `yaw_deg`, `z_ticks`.

### carbon_plot_main.rs

Okunan/yazılan alanlar: `_carbon_axis_state`, `analysis`, `auto_bounds`, `axis_limits`, `axis_powers`, `bounds`, `camera`, `config`, `count`, `empty_message`, `entries`, `error_bar_direction`, `error_bars_enabled`, `force_error_bars`, `grid_visible`, `hits`, `id`, `indices`, `kind`, `language`, `legend_style`, `limits`, `main_scene`, `manual_limits`, `map_scene`, `marker`, `markers`, `name`, `native_points`, `outliers`, `outline`, `plot_edit`, `plot_type`, `points`, `powers`, `raw_bounds`, `result`, `segments`, `series`, `shape`, `source_index`, `style`, `symbol`, `title`, `x`, `x_axis_label`, `x_categories`, `x_err`, `x_is_numeric`, `x_label`, `y`, `y_axis_label`, `y_err`, `y_label`, `y_max`, `y_min`, `y_padding`, `z`, `zero_origin`, `zero_origin_y`.

JSON nesne anahtarları: `alpha`, `analysis`, `auto_limits`, `axis`, `bin`, `bounds`, `camera`, `chart_type`, `col_index`, `config`, `counts`, `distribution`, `edges`, `empty`, `enabled`, `fills`, `histogram`, `hits`, `id`, `kind`, `kpi`, `labels`, `limits`, `log_y`, `main_scene`, `map`, `markers`, `message`, `name`, `notes`, `ok`, `palette`, `paths`, `plot_edit`, `point`, `point_count`, `points`, `raw_bounds`, `raw_y`, `recipe`, `result`, `role`, `row_identity`, `sd`, `series`, `show_grid`, `show_labels`, `source_index`, `suggested_title`, `supported`, `symbol`, `text`, `theme`, `value`, `view_bounds`, `width`, `x`, `x_categories`, `x_is_numeric`, `x_label`, `x_positions`, `x_title`, `xyz`, `y`, `y_title`, `z`.

### carbon_plot_layout.rs

Okunan/yazılan alanlar: `action`, `analysis`, `assignments`, `axis_auto`, `axis_powers`, `axis_tick_digits`, `binding`, `camera`, `chart_type`, `config`, `definition`, `definitions`, `dpr`, `entries`, `expected`, `geometry_revision`, `grid_major_visible`, `grid_minor_visible`, `grid_visible`, `height`, `id`, `index`, `indices`, `kind`, `kpi`, `lang`, `legend_columns`, `legend_rows`, `legend_style`, `main_scene`, `message`, `name`, `native_points`, `new_panels`, `ok`, `opaque`, `own_x`, `paths`, `plot_edit`, `plot_type`, `point_count`, `points`, `recipe`, `result`, `series`, `sheet_cells`, `show_grid`, `source`, `source_definitions`, `style`, `suggested_title`, `target`, `target_definitions`, `theme`, `width`, `x`, `x_axis_label`, `x_grid_subdivisions`, `x_range`, `x_sheet`, `x_source`, `x_tick`, `x_title`, `y`, `y_axis_label`, `y_grid_subdivisions`, `y_tick`, `y_title`, `zero_origin`, `zero_origin_y`.

JSON nesne anahtarları: `accent`, `analysis`, `axis`, `axis_border_color`, `axis_border_opacity`, `axis_border_width`, `axis_label_bold`, `axis_label_color`, `axis_label_italic`, `axis_label_opacity`, `border`, `button_active`, `button_border`, `button_bottom`, `button_pressed`, `canvas_bg`, `colors`, `config`, `control_height`, `defaults`, `definition`, `disabled_series`, `font_family`, `font_size_label`, `font_size_tick`, `fonts`, `footer_inset`, `gap`, `graph_background_color`, `graph_background_opacity`, `grid`, `hud_bg`, `hud_border`, `label`, `label_width`, `lang`, `legend`, `legend_background_color`, `legend_background_opacity`, `legend_bg`, `legend_bold`, `legend_border`, `legend_border_color`, `legend_border_width`, `legend_font_family`, `legend_font_size`, `legend_frame`, `legend_italic`, `legend_left`, `legend_text_color`, `major`, `manual_series`, `marker_ring`, `minor`, `muted`, `name`, `nice_x_ticks`, `normalization`, `open_axes`, `own_x`, `panel`, `plot_bg`, `plot_edit`, `recipe`, `selection`, `series`, `sheet_cells`, `show_grid`, `show_labels`, `solid_bars`, `subtext`, `surface`, `text`, `tick`, `tick_bold`, `tick_color`, `tick_font_family`, `tick_italic`, `tick_opacity`, `title`, `version`, `x`, `y`.

## Bağımsız core science girişi — Aşama 3c-2

```rust
pub fn compute_science_plan(
    request: &serde_json::Value,
    units: &dyn carbonplot_core::units::UnitResolver,
) -> carbonplot_core::Result<serde_json::Value>
```

Sahibi `carbonplot_core::science`; yukarıdaki science request/result alanları
aynıdır. PyO3 `CarbonPlotLayout::science_plan_json` wrapper'ı burada yoktur;
JSON string parse/serialize ve Python exception sınırı hostta kalır.
Bu Value girişinde kaynak Err dalı yoktur: fit reddi fit_notes, geçersiz
contour/surface valid/note ile döner. Parametre eklenmesi katalog sahipliğini
hosta verir; affine hesap sırası aynıdır. Uyumluluk hostu bilinmeyen/boyut
hatalarında özgün katalog metnini Error Display olarak iletmelidir.

## Stage 5a: independent provider metadata

### P15/P16 refresh (2026-11-16)

Main cartesian snapshots acknowledge `main_scene.tight_bounds = true`. Automatic
numeric limits use all prepared primitives (errors, stacks and fits), without
implicit padding; constant series retain a finite viewing span. Explicit zero
origins, category extents, padding and manual limits retain their priority.
Initial preparation and cached style reframing reject nonfinite or overflowing
axis spans with `ValueError: CarbonPlot axis span exceeds the finite display range.`
Both Python snapshot/style transports propagate that error. Rust `main_plot::reframe`
now returns `Result<(), String>`; Rust callers must propagate or handle it.
The additive JSON acknowledgement and corrected bounds preserve the Python call
signatures, capability list and ABI 1 / package version 0.1.0, matching Datenburg's
already deployed P16 downstream patches. Consumers pin the new wheel checksum and
clean source commit. XYZ preparation and raster bytes are unchanged.

`carbonplot_abi_version() -> int` returns **1**; `carbonplot_version() -> str` returns the crate version; `carbonplot_capabilities() -> list[str]` advertises exactly the nine existing callable capabilities. These three metadata functions extend module introspection only. Python methods, JSON and numerical behavior are unchanged. Datenburg ABI 11 is not claimed. The Windows release uses PyO3 `abi3-py310` and links `python3.dll`; `scripts/package_py.py --output <directory>` builds a cp310-abi3-win_amd64 wheel plus a SHA-256 manifest and the identical neutral publication source. Cross-interpreter runtime verification remains a downstream Sandbox gate.

## CarbonPlot 0.2.0

The Python extension keeps ABI 1 and the nine capabilities. The Rust borrowed API
adds Bar and ScatterFit. The scientific linear fit uses translated, scaled
coordinates and compensated sums. Constant X is singular. Large offsets and
tiny nonzero X spans no longer trigger a fixed tolerance rejection. The desktop
scatter path retains the existing 100 samples and its Qt arithmetic order.

Scale tolerances for fits, linear axes, contours, surfaces, percentage normalization,
smoothing and numeric X headers shrink with data below
one. Data of magnitude one or more keeps the earlier thresholds. Samples count as
distinct relative to the sampled X span. Bar width follows dense spacing. The 0.01
floor applies only up to 75% of the mean spacing.
