# Dondurulmuş fixture ve aktarım envanteri

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

Kaynak kök: `D:/MySoftware/Datenburg`. İnceleme: 14 Kasım 2026; yalnız statik okuma, test/build/GUI çalıştırılmadı.
Kaynak dosyaların ham SHA-256 kayıtları: [PROVENANCE.md](../docs/PROVENANCE.md).

## Birebir kopya

`tests/data/carbon_plot_3d_raster_golden.json` → `fixtures/carbon_plot_3d_raster_golden.json`.
Kaynak ve kopya hash’i PROVENANCE tablosunun ilk satırında aynıdır; ayrıca byte eşitliği doğrulanmıştır.
Dosyanın içindeki 10 RGBA golden hash değiştirilmedi, yeniden üretilmedi. Dosya hash’i ile içindeki raster hash’leri farklı kavramlardır.
`tests/data/` altında başka dosya yoktur. İncelenen testlerdeki diğer sayısal girdiler Python içinde literal/formül/seed ile tanımlıdır; bağımsız saf veri dosyası bulunmadığından ek fixture oluşturulmadı. Python test kodu kopyalanmadı.
Tablodaki sayılar/formüller mevcut testlerden belgeye alınan beklentilerdir; yeni hesaplanmış veya çalıştırılmış oracle değildir. “Evet” sonraki aşama aktarım adayı demektir, bu aşamada test aktarımı değildir.

## Vaka tablosu

Test dosyaları `tests/` altındadır. Uzun vaka adları kaynak fonksiyon adlarıyla aynıdır; aynı fonksiyon içindeki alt vakalar ayrıca belirtilmiştir.

| Test dosyası | Vaka adı | Girdi | Beklenen | Core’a taşınır mı |
|---|---|---|---|---|
| Layout/workbook modeli | test_carbon_plot_assignment_menu, _multiplot, _range_highlights, _series_management, _shared_horizontal, _sheet_tabs | Panel/recipe/seri kimliği, toplu/tekli atama, snapshot/restore, sheet/history/dimension/draft range | Aday state atomik commit; hata sonrası eski snapshot; kimlik ve X bağı korunur | Aşama 3d: 14 kaynak Rust testi + 8 integration testi; ayrıntılar aşağıda |
| test_carbon_plot_3d_raster_golden.py | test_raster_bytes_match_pre_banding_golden | n=120 smooth: sin(x×.011)cos(y×.017)×4+x×.0003; n=300 steep: 40sin(x×.45)cos(y×.37)+.02x; 760×500; minor_grid=true; varsayılan kamera; surface/surface_wire/line_points/points/hidden_line | RGBA SHA-256, kopyalanan JSON’daki 10 sabit değere birebir eşit | Evet; sabit hash değişmez |
| test_carbon_plot_picking.py | test_index_equals_complete_scan_across_views_and_sources | NumPy default_rng(413), normal 2×N; N=255/256/4096; random/sorted/vertical/coincident/high_origin/gaps/log_values; ikinci seri ters; rect=[40,20,760,500], [0,0,-760,250], [100,-20,0,500]; 32 sorgu; radius=0/1/10/50/-10/1000 | İndeksli pick tam taramayla aynı; ters domain ve 1e-15 span da aynı | Evet; RNG semantiği sabitlenmeli, bu aşamada örnek üretilmez |
| test_carbon_plot_picking.py | test_boundary_and_tie_selection_survive_tree_partition_order | x=[0,1,-1,0], y=[1,0,0,-1], 256 tekrar, iki aynı seri; domain=[-1,1,-1,1], rect=[0,0,20,20], pos=[10,10]; radius=0/nextafter(10,0)/10/nextafter(10,+inf)/-10/1e308/inf/NaN | Tam taramayla eşit; radius=10 için (series,index)=(1,1023) | Evet |
| test_carbon_plot_picking.py | test_source_replacement_mutation_full_snapshots_and_style_keep_index_current | 2048 linspace(0,100), sin/cos serileri; y+=.5, seri sırası ters, x yenileme, renk #DC2626, full snapshot; domain=[0,100,-2,2] | Her adımda dört sorgu tam taramayla aynı | Evet; NumPy mutasyon transport’u hostta |
| test_carbon_plot_picking.py | test_empty_source_replaces_previously_indexed_geometry | 1024 sıfır noktasından boş x/y’ye geçiş | Pick None; eski geometri seçilmez | Evet |
| test_carbon_plot_picking.py | test_json_snapshot_clears_previous_index_and_nonfinite_queries_keep_scan_semantics | x=linspace(-2,2,1024), y+=10; JSON snapshot; domain NaN / rect inf sorguları | Referans taramayla aynı | Evet |
| test_carbon_plot_3d_retention.py | test_retained_surface_matches_fresh_scene_on_camera_material_and_size_changes | 6×7, z=(x²+y)/5, (2,2)=null; surface/surface_wire/wireframe/hidden_line; ratio=1/2; dört kamera, perspektif/equal_scale; grid/smooth/palette ve boyut değişimi | generation hariç paket, RGBA ve triangle-centroid pick fresh scene ile birebir aynı | Evet |
| test_carbon_plot_3d_retention.py | test_series_colors_opacity_and_gaps_survive_repeated_camera_frames | a=[[0,0,0],null,[1,2,3],[2,3,1]], b=[[0,0,1],[2,2,3]]; points/lines/line_points; beş kamera, alpha/size/width/shape değişimi | Retained packet ve pixels fresh ile aynı | Evet |
| test_carbon_plot_3d_retention.py | test_invalid_material_does_not_poison_cached_colors_or_topology | matrix=[[1,2],[3,4]]; palette=[] veya shapes=[unknown] | ValueError; önceki geçerli frame aynı, triangles=2 | Evet |
| test_carbon_plot_3d_retention.py | test_descending_numeric_coordinates_and_log_surface_retain_scientific_meaning | matrix=[[1,10],[10,100]], x_labels=[2,1], y_labels=[1,2], log Z; iki kamera | limits X=[1,2], ilk raw X=2; pick surface Z=10^(kaynak log10 Z ortalaması); fresh ile eşit | Evet |
| test_carbon_plot_3d_retention.py | test_marker_classification_keeps_analytic_coverage | points=[[0,0,0],[1,0,1],[.5,0,.5]], yaw=pitch=0, size=8, 420×300 | 11×11 alanda circle=49, square=81, diamond=41, triangle=41, none=0; sağ-alt piksel square/triangle, sağ-üst yalnız square | Evet; CPU raster oracle |
| test_carbon_gpu3d_payload.py | test_raw_float64_identities_gaps_and_exact_topology | [[1e12,0,1],null,[1e12+.25,2,4],[1e12+.5,3,5]], lines, name=Measured (K) | version=1; vertices=3; raw tam f64; identities=[0,0,0,2,0,3]; lines=[1,2]; names aynı | Evet |
| test_carbon_gpu3d_payload.py | test_surface_payload_matches_cpu_topology_and_shared_vertex_colors | [[1,2],[3,4]], labels=X (m)/Y (s)/Z (K), 600×400 vector CPU | vertices=4, triangleIndices=6, lineIndices=8; triangles=[0,1,3,0,3,2]; raw XYZ aynı; round(rgb×255) CPU face renkleriyle aynı | Evet |
| test_carbon_gpu3d_payload.py | test_supported_modes_and_exact_binary_lengths | 2×2 matrix; surface/surface_wire/wireframe/hidden_line/points/lines/line_points | metadata mode aynı; bytes=68V+4T+4L; raw offset mod8=0 | Evet |
| test_carbon_gpu3d_payload.py | test_invalid_material_fails_explicitly | mode=bars; palette=[]/tek stop; unknown=true; alpha=100; dashes=[2,3]; square; sizes=[2,3]/[-1] | ValueError | Evet; Python exception eşlemesi py’de |
| test_carbon_gpu3d_payload.py | test_large_scene_keeps_all_vertices_and_source_indices | 100001 nokta [i,i mod7,i mod13], points | vertices=100001, source indices=0..100000; azaltma yok | Evet |
| test_carbon_gpu3d_payload.py | test_gpu_camera_update_is_atomic_and_does_not_prepare_cpu_frame | 2×2 matrix; yaw=32 ardından zoom=-1 | yaw=32 korunur; frame_generation artmaz; invalid zoom ValueError | Evet |
| test_carbon_gpu3d_payload.py | test_worker_counts_produce_bit_identical_complete_binary | 80×75 matrix, z=i+j; worker=1/2/4 | metadata UTF-8 + binary birleşimin SHA-256’sı tüm worker’larda aynı; sabit golden hash yok | Evet; subprocess host harness değişir |
| test_carbon_heatmap_native_colors.py | test_native_colors_equal_original_for_every_cell | random.Random(473), 100×100 uniform(-10,100); boş satır, None/NaN/±inf/±0/1e-300/1e300; boş/tek/tüm HEATMAP_STOPS; linear/log | Eski Qt/Python referansıyla her hücre ve limit eşit; satır uzunlukları aynı | Kısmen; renk çekirdeği evet, Qt oracle hostta; palet tanımları host kaynağından sabitlenmeli |
| test_carbon_heatmap_native_colors.py | test_rounding_clamping_and_degenerate_ranges | [0,.5,1,1.5,2.5,3.5,254.5,255,null]; stops=[[0,255,10],[1,0,11]]; limits=[0,1]/[1,1]/[2,-2]/[-1e308,1e308]; linear/log | Ties-even, clamp ve degenerate davranış Qt referansıyla aynı | Kısmen; sayısal kernel core, QColor oracle host |
| test_carbon_heatmap_native_colors.py | test_native_color_bytes_are_independent_of_worker_count | 257×389 z=(r×389+c)/100-20; üç RGB stop; limits=[-20,1000]; linear/log; workers=1/2/4 | Serileştirilmiş renk sonuç SHA-256’ları eşit; sabit hash yok | Evet |
| test_carbon_heatmap_native_colors.py | test_native_heatmap_pixels_and_hit_receipts_equal_original | 3×4 cells, DPR=1/1.5/2; log/reverse/labels/record_hits | QImage, SVG ve hit receipt referansla eşit | Hayır; Qt host testi |
| test_carbon_heatmap_index.py | test_index_matches_full_rect_replay_at_centers_edges_gaps_and_outside | shape=3×4/13×17/100×1000; (r+c) mod7=0 hücre null; reverse bool; random.Random(986); merkez/kenar/nextafter/dış noktalar | Son çizilen dolu hücre inclusive containment ile kazanır; export canlı hit frame’i değiştirmez | Kısmen; aday sırası core, QRectF/export/lifecycle host |
| test_carbon_heatmap_index.py | test_empty_grid_has_no_candidates | plot=[0,0,100,100], position=[20,20], shape=[0,5]/[5,0]/[0,0] | [] | Evet |
| test_carbon_plot_all_types.py | test_histogram_matches_numpy_auto_edges_and_counts | [1,2,3,4], 12×3, [1,2,3,100,200], 0..36; mode=6 | NumPy histogram auto counts tam, edges atol=rtol=1e-13 | Evet; NumPy referans harness ayrı |
| test_carbon_plot_all_types.py | test_box_and_violin_use_full_sample_quartiles_and_keep_source_indices | [100,2,1,3,4,5,-100,null], modes=4/5 | count=7; summary[1:4]=NumPy P25/P50/P75; box outliers=[-100,100]; fills dolu | Evet |
| test_carbon_plot_all_types.py | test_summary_uses_sample_sd_and_centered_fit_retains_large_origin_accuracy | y=[1,2,4,7], mode9; x=1e12+[0..5], y=3(x-1e12)+7, mode8 | mean=3.5, sample SD(ddof1); fit y abs hata≤1e-10 | Evet |
| test_carbon_plot_all_types.py | test_gaps_errors_and_bands_are_native_geometry_without_bridging_missing_samples | x=[0,1,2,3],y=[1,null,3,4]; error x=[1,2],y=[10,20],xerr=[.2,.3],yerr=[2,4]; band min=[1,null,3],max=[2,null,4] | Path gap korunur; error segmentleri [[1,8],[1,12]], [[1.7,20],[2.3,20]]; band fills=2 | Evet |
| test_carbon_plot_all_types.py | test_xyz_rotation_stays_native_and_wireframe_uses_only_measured_grid_edges | 4×3 grid z=x²+2y; modes0/1/2/12; camera=[25,45] | Raw Z/analysis aynı, projected paths değişir; wireframe=17 ölçülmüş kenar | Kısmen; native geometri evet, owner/render host |
| test_carbon_plot_all_types.py | test_marker_style_and_zero_origin_update_cached_scene_without_changing_statistics | 11 nokta 0..10; square size8 count3; histogram y=[1,2,4,7], zero_origin_y=true | markers x=[0,5,10], analysis aynı; bounds Y alt=0 | Evet |
| test_carbon_plot_all_types.py | test_vertical_axis_has_one_zero_and_keeps_nonzero_tick_coordinates | x=[0,1], y=[0,1e-8], zero_origin_y=true, power0/9, 800×500 | İlk tick0, tek “0”, benzersiz label; tick/power rel=.001 | Evet |
| test_carbon_plot_science.py | test_replicate_grouping_sd_se_ci95_outlier_uncheck_and_legend_toggle | P20-1/2/3 ilk sütun 500/530/560; diğer sütunlar 200/230/260 ve 80/95/110; ayrı P40, AA6061-T4/T6 | P20 n3 mean530 SD30; SE=30/√3; CI95=4.302652729911275×30/√3 rel1e-6; son örnek çıkarılınca n2 mean515; T4/T6 birleşmez; duplicate410/430→420 | Kısmen; istatistik core, widget/toggle/HUD host |
| test_carbon_plot_science.py | test_all_seven_physical_curve_fit_models_and_arrhenius_celsius_kelvin_parity | x=1..5; Lin=[5,8,11,14,17], Quad=[3,9,19,33,51], Cubic=[2,10,30,68,130], Pow=[2,8,18,32,50] | linear/poly2/poly3/power R²>.9999 | Evet; UI seçimleri ayrılır |
| test_carbon_plot_science.py | test_all_seven_physical_curve_fit_models_and_arrhenius_celsius_kelvin_parity (Arrhenius/Boltzmann) | T=300/400/500/600 K; A=1.5e4, Ea25, R=.008314462618, y=A exp(-Ea/RT) altı ondalık; Celsius karşılığı; Boltzmann T=-100/-60/-20/0/20/60/100, 20+200/(1+exp(-T/18)) dört ondalık | K/C Ea≈25 rel1e-3, R²>.9999; Boltzmann R²>.999; exp demo P20/Single R²>.99 ve fit_notes | Kısmen; birim katalog enjeksiyonu gerekir, SVG/UI host |
| test_carbon_plot_overlays.py | test_native_coordinate_contract_round_trip_and_known_pixels | rect=[40,20,600,400]; linear domain=[1e9,1e9+10,-30,60], point=[1e9+3,12]; log domain=[0,6,0,9], point=[100,10000]; reverse bool | Linear normalized=(.3,48/90), reverse=(.7,42/90); log=(1/3,5/9), reverse=(2/3,4/9); roundtrip rtol1e-12 | Evet |
| test_carbon_plot_overlays.py | test_invalid_and_broken_coordinates_are_not_silently_linearized | rect=[0,0,100,100], domain=[0,10,0,100], break10..90 lower=.45 gap=.1 | Gap noktaları null; geçersiz projection ValueError | Evet; overlay editor ayrı |
| test_carbon_plot_3d.py | test_nearest_visible_sample_wins_depth_tie_and_preserves_identity | [[0,-1,0],[0,1,0]], yaw=pitch=0, 760×500 | Aynı ekran XY; pick=[0,1,0], series_id=raw, source_index1, interpolated=false; RGBA 760×500×4 | Evet |
| test_carbon_plot_3d.py | test_missing_samples_break_lines_and_surface_cells_stay_holes | [[0,0,1],null,[2,1,2]] lines; 3×3 matrix merkez null | segments0; surface points8 triangles0 | Evet |
| test_carbon_plot_3d.py | test_large_offsets_raw_precision_and_camera_cache | [[1e12,0,1],[1e12+.25,2,4]], orbit40/20 | Aynı frame generation aynı; orbit generation+1; raw .25 fark korunur, projected nokta değişir | Evet |
| test_carbon_plot_3d.py | test_invalid_camera_is_atomic_and_perspective_preserves_raw_xyz | [[0,0,1],[1,2,3]], zoom=-1, sonra perspective | ValueError, generation korunur; perspective raw XYZ aynı | Evet |
| test_carbon_plot_3d.py | test_log_axes_exclude_invalid_samples_without_joining_gaps | [[1,1,10],[0,2,20],[100,3,30]], logX, lines | points2 segments0; source indices=[0,2] | Evet |
| test_carbon_plot_3d.py | test_surface_interpolation_is_explicit_and_uses_measured_vertices | [[0,0,0],[1,0,1],[0,1,1],[1,1,2]], yüz centroid’i | triangles2; interpolated=true; üç kaynak id; z≈x+y | Evet |
| test_carbon_plot_3d.py | test_full_geometry_export_and_bounded_screen_packet | 5000 nokta [i,i mod17,i mod11], lines | Screen samples4096, vector samples5000, lines4999 | Evet |
| test_carbon_plot_3d.py | test_saved_camera_contract_rejects_unknown_fields | perspective, pan=[.1,-.2], material=surface_wire, lighting=false; camera.typo=1 | pan korunur; unknown alan ValueError | Evet |
| test_carbon_plot_3d.py | test_descending_numeric_surface_coordinates_keep_physical_spacing | matrix2×3, x_labels=[10,2,0],y_labels=[20,5]; sonra X=[0,10,2] | İlk üç XYZ=[10,20,1]/[2,20,2]/[0,20,3]; nonmonotonic ValueError | Evet |
| test_carbon_plot_stability.py | test_rust_raster_budget_holds_for_dpi_and_export | size=960×600/3840×2160/6000×180/180×6000/9000×100/12000×9000; DPR1/1.25/2/3; scale1/4; AA true, interaction false | Her kenar32..8192, alan≤16777216, ratio(0,8], floor fark<1.01 | Evet |
| test_carbon_plot_stability.py | test_rust_raster_plan_rejects_invalid_values_without_allocating | [960,600,1,1] her alanını sırayla 0/-1/NaN/inf yap | ValueError; allocation gerektirmez | Evet |
| test_carbon_plot_stability.py | test_downsampled_native_markers_stay_valid_below_one_pixel_scale | Tek [0,0,0]; 100×100; pixel_ratio=.005, size=.035,width=.005; beş shape | none hariç alpha dolu en az bir pixel | Evet; veri downsampling yapılmaz |
| test_carbon_plot_native_transport.py | transport/cache/Qt decode vakaları | NumPy stride/alignment, lazy points slice, fingerprint, Qt path bytes | Sahiplik/slice/cache ve Qt decode parity | Kısmen; owned veri/kimlik core; Python/NumPy/Qt protokolü adaptörde |
| test_carbon_plot_render_parity.py | Qt pixel parity vakaları | DPR/font/stil ve painter sahneleri | Referans QImage/vector replay eşitliği | Hayır; host oracle |
| test_carbon_plot_dense_markers.py | yoğun marker ekran/export vakaları | <100000 / ≥100000 marker, sprite/şeffaflık ve export | Stamp yalnız uygun yoğun ekran; export tam primitive replay | Kısmen; sayısal eşik/sıra core, Qt picture/export host |

## Sınırlar ve açık aktarım işleri

### Aşama 4b aktarım durumu

- Aşama 3a'nın aşağıdaki **ertelendi** kayıtları artık tarihsel kayıttır:
  encode_path/QDataStream, marker_picture/QPIC, path/typed_path/
  clipped_typed_path/tiles girişlerinin tamamı `carbonplot-qt-codec` içindedir.
  Core nötr eleman ve noktaları sağlar; Qt/PyO3 dependency'si eklenmedi.
- `main_plot_path`, `main_plot_tiles`, `main_plot_marker_picture` Python'a
  eklendi. `main_plot_markers`/`main_plot_marker_stamp` zaten Aşama 4a'daydı;
  kaynak davranışları yeniden karşılaştırıldı. Bu ailede eksik metot yoktur.
- `tests_py/test_qt_codec.py`: native_transport 184–211 Qt byte decode/gap/
  duplicate/source tie; 282–287 nonmonotonic stream; 321–326 unknown QPIC;
  dense_markers 46–89'un native threshold/full marker/stamp/million sonuçları;
  render_parity 15–29/49–53 full source pick, 129–139 dense tile vertex/gap ve
  234–256 seed92 fractional QPIC girdileri taşındı. Saf stamp kaynak Rust
  unit testi zaten core'dadır. Satır/hash ayrıntısı PROVENANCE.md'dedir.
- **Datenburg'da kalan host oracle'ları:** native_transport 122–158 Qt QRectF
  label oracle (saf hesap önceden core'da); render_parity QImage pixel equality,
  font/DPR, canvas/widget backing-store/cache/hover/transparent background ve
  export; dense_markers sequential QPainter sprite pixel oracle ve ekran
  widget katman seçimi. Million-marker `<1 saniye` eşiği performans oracle'ı
  olarak hostta kalır; native milyonluk çıktı ve tam marker sayısı burada
  doğrulanır. Qt GUI açılmadı, piksel render oracle çalıştırılmadı.
- Kanıt: Rust **24.711** exact byte/Option grubu (debug/release); mevcut
  `.pyd` ile **1.276** karşılaştırma / **973** tam byte tamponu; sıfır fark.
  Python **229/229**, frozen golden değişmeden **10/10**.
  Tam komutlar/ortam/sınırlar: [STAGE4B_VALIDATION.md](../docs/STAGE4B_VALIDATION.md).

### Aşama 3c-1 aktarım durumu

- `scene3d/mod.rs` beş kaynak Rust testini taşır; banded/single-pass RGBA
  ve f32 depth bitleri 2/3/7/16/157/400 band için eşittir.
- `tests/stage3c1.rs`: retention dosyasındaki beş saf recipe ailesi;
  native camera/depth/tie/topology/gap/log/large-origin/clip, full vector ve
  4096 screen sınırı, stroke/pattern/opacity/shape, saved-view unknown field;
  raster budget'ın 48 geçerli ve 16 geçersiz girdisi, subpixel marker taşındı.
- GPU raw f64/id/gap/topoloji/shared color, yedi mode/exact length,
  invalid material, 100001 tam kaynak indeksi, atomic GPU camera ve
  80×75 payload worker parity beklentileri Rust'ta; worker kapsamı 1/2/4/8.
- Frozen golden değişmedi: Python tarifinin işlem sırasıyla aynı 120 smooth /
  300 steep girdiler, 760×500 RGBA, **10/10 hash × 1/2/4/8 worker**.
  Debug ve release sonuçları STAGE3C1_VALIDATION.md'dedir.
- Qt widget/export/persistence, Python exception/GIL/bytes protokolü,
  GPU viewer/fallback ve Datenburg facade hostta kaldı. Yeni pencere yoktur.
  Bu kayıttan önceki “statik referans” metinleri tarihsel envanterdir.

### Aşama 3b aktarım durumu

- `analysis.rs`: altı kaynak Rust testi; `axes.rs`: dokuz kaynak Rust testi
  (sıcaklık testleri test-only resolver alır). Main kaynak dosyasında Rust testi yoktur.
- `tests/stage3b.rs`: all_types histogramın dört NumPy auto örneği; box/violin
  tam örnek quartile/outlier/KDE/source_index; sample SD, büyük origin fit,
  gap/error/band, cached marker, zero-origin/zero-span/overflow span,
  multiplier tick ve XYZ measured wire/rotation saf beklentileri taşındı.
- Axes scale testlerinin saf manual break/invalid note, bağımsız log Y2 ve
  top-X mod beklentileri ek integration testinde; auto break, Y2, log/minor/
  superscript/reverse ve gerçek sıcaklık pozisyonları kaynak unit testlerinde.
  Qt hit mapping, SVG, widget, ayar ve cache lifecycle testleri hostta kaldı.
- Yeni frozen fixture/golden üretilmedi veya değiştirilmedi. Histogram
  literal referansları NumPy 2.5.4 `histogram(..., bins="auto")` ile kontrol edildi;
  kaynakta belirtilen 1e-13 toleransı korunur. Bit/string eşdeğerliği ayrı oracle
  aracındadır: `docs/STAGE3B_VALIDATION.md`.

### Aşama 3a aktarım durumu

- **Taşındı:** coordinates içindeki 3, labels içindeki 2, navigation_tests içindeki
  4 ve saf paint stamp içindeki 1 kaynak Rust testi. Labels/navigasyon için bu
  tablodan ayrı yeni frozen fixture oluşturulmadı.
- **Taşındı:** picking sınır/tie, eşik/gap/ters ve dejenere viewport, source
  replacement/mutation/style/JSON yeniden kurma, boş source ve nonfinite sorgu
  beklentilerinin saf kısmı `crates/carbonplot-core/tests/stage3a.rs` içinde.
  Layout cache invalidation ve NumPy transport/lifecycle bu aşamada taşınmadı;
  yeni request için yeni PickIndex oluşturulur, eski indeks yeni request ile kullanılmaz.
- **Taşındı:** bilinen coordinate piksel/roundtrip ve invalid domain; heatmap boş
  shape, painter sırası/inclusive kenar/gap; ties-even/nonfinite ve 1/2/4 worker
  byte eşitliği; marker [0,5,10] seçimi ve path gap beklentileri.
  Qt QRectF/QColor oracle ve export/lifecycle testi çalıştırılmadı.
- **Eşdeğerlik:** NumPy `default_rng(413)` tarifinin 21 veri kümesi ve 2079
  sorgusu sabit JSON girdisinden okunur. Rust karşılaştırması için
  `tools/equivalence/README.md` içindeki `stage3a --pinned` komutunu kullanın.
  İlk üretimin kanıtı `docs/STAGE3A_VALIDATION.md` içindedir.
- **Ertelendi — ayrı Qt adaptörü:** paint `encode_path` QPainterPath/QDataStream
  byte kodlaması (:280–292), `marker_picture` QPicture/QPIC (:82–157), bunları
  çağıran `path`, `typed_path`, `clipped_typed_path` byte girişleri ve `tiles`.
  Saf prefix (:253–279) nötr `path_elements`, clipping (:205–252) `clipped_points`
  olarak core'a alındı. Qt formatı/CRC/opcode byte yazımı core'a alınmadı.
  `stamp_markers` opak sprite üzerinde saf source-over hesabıdır; Qt codec değildir.

Map SVG/DLL, font bytes, Qt pixel oracle ve UI PNG’leri saf numerik fixture sayılmadı; kopyalanmadı. Science contour/surface, axes scale ve layout/workbook testleri sonraki aşamalarda domain/host olarak ayrıca bölünecek; EXTRACTION_MAP bölüm 6–7’deki adaylar kabul edilmiş yeni golden değildir.

### Aşama 3d aktarım durumu

- Layout 11 ve Workbook 3 dosya içi Rust testi port edildi. Workbook tab
  testi dil bağımsız command/enabled beklentisine çevrildi; yerelleştirilmiş
  etiket kontrolü hosta aittir. Shared horizontal'ın üç kaynak Rust testi
  private/legacy/shared bağ, commit kimliği ve round-trip'i kapsar.
- `tests/stage3d.rs`: assignment_menu aynı adlı takas, duplicate/missing/
  repeated/index/capacity batch atomik reddi ve stale expected; multiplot
  private-X, numeric/categorical uyumsuzluğu, disabled/Y2 aktarımı, legend/
  title recipe validasyonu ve reset; bozuk JSON/restore reddi ve round-trip.
- Range highlights: tüm shared owner'lar, dört farklı XY rengi, overlap,
  draft replacement, geçersiz/rectangular/out-of-sheet range atlama ve
  presentation-only sorgunun workbook'u değiştirmemesi.
- Series management: özgün sparse/selected/filtered pivot tablosu × iki
  orientation × dört normalization; tüm series/heatmap/KPI/label sonuçları.
- Sheet tabs: inactive id ile rename/close, survivor seçimi, son sayfa/stale
  kimlik komutları; bağımsız history/dimension ve opak sürümlü host state'i,
  invalid document atomik reddi. Owned points gap/source index/row identity
  ve bağımsız sahiplik; retained main request/path/pick/style/revision testleri.
- **Ertelendi:** PyO3 constructor/exception/GIL ve eski Python metot imzalarını
  saran facade; CarbonPlotPoints negatif indeks/slice/lazy Python nesneleri,
  `main_points: Vec<Py<...>>`, NumPy stride/alignment/fingerprint, transport
  dönüşüm sayacı ve Python nesne cache'i. Transport dosyası core'a alınmadı;
  yalnız 14–38 owned veri/metadata modeli ayrıldı.
- **Ertelendi:** sidebar widget boyut/renk tokenları ve sidebar profil dalı;
  yerelleştirilmiş sheet_tab_menu etiketleri; Qt path/QPicture/tiles byte
  kodlama, painter/font/export, widget olay/cancel/history/settings ve
  pencere kalıcılığı host testleri. Yeni pencere oluşturulmadı.
- Frozen fixture/golden değişmedi. Eşdeğerlik kapsamı ve istisnaları
  [STAGE3D_VALIDATION.md](../docs/STAGE3D_VALIDATION.md) içinde; UI testleri
  çalıştırılmış veya tüm Python davranışı eşdeğer ilan edilmiş değildir.
RNG testlerini Rust’ta farklı generator ile yeniden üretmek parity kanıtı sayılmaz; mevcut algoritmayı koruyan harness veya ayrıca onaylanmış sabit veri aktarımı gerekir. NaN/inf/signed-zero, serde JSON ve Python transport farklılıkları göz ardı edilmez.
