# Aşama 1 kararları — 14 Kasım 2026

1. **Çıktı ve kapsam.** Yalnız CarbonPlot altında iskelet, mevcut fixture kopyası ve sözleşme oluşturulur. Datenburg yalnız okunur. `carbon_plot*.rs` uygulama kodu, Python testleri ve Datenburg manifestinin tamamı taşınmaz. Core şu an yalnız `#![forbid(unsafe_code)]` içerir; bağımlılık eklenmez.
2. **Katmanlar.** `carbonplot-core` owned Rust veri, f64 hesap, kimlik, plan, retained CPU 3D ve ileride isteğe bağlı layout/workbook domain’ini tutar. `carbonplot-py` PyO3/NumPy, GIL, Python nesne/slice/fingerprint ve hata eşlemesini tutar; bu aşamada yalnız workspace dışı manifesttir. Gelecekte `carbonplot-qt-codec`, QPainterPath/QDataStream/QPicture biçimlerini tutar; şu an crate oluşturulmaz. Font ölçümü, Qt painter/export, harita sağlayıcısı, WebView viewer ve storage/formül hosttadır. Core Python/Qt nesnesi saklamaz.
3. **Birim çözücü.** Doğrulanmış Kelvin affine/boyut sonucunu sağlayan `UnitResolver` enjekte edilir. Datenburg adaptörü mevcut `graphcalc_worksheet::units::temperature_unit_kelvin_affine` kaynağına delege eder. Core içine Celsius/Fahrenheit offset/alias tablosu veya GraphCalc bütünü kopyalanmaz. Bağımsız kullanım için katalog sağlayıcısının sahibi sonraki aşamada seçilir.
4. **Executor.** Hostun sağlayabildiği bounded Rayon pool handle veya generic executor kullanılır. Generic `install` metodu olan object-safe trait uydurulmaz. Datenburg’un global pool sahibi/thread adı core’a alınmaz; worker/band/sıra değişimi frozen raster ve binary byte parity ile doğrulanmalıdır. Pool sahipliği/worker varsayılanı Aşama 2’de kararlaştırılır.
5. **Numerik yardımcılar.** Sonraki aşamada `accurate_numeric` içinden yalnız `compensated`, `mean`, `lerp`; `plot_distribution` içinden `percentile`, `geometry_json` ve bunların Distribution/statistics/box/violin/KDE bağımlılık kapanımı birebir kopyalanır. Bu aşamada hiçbiri kopyalanmaz. Kaynak hash/provenance ve mevcut parity beklentileri korunur; NumPy/PyO3 girişleri taşınmaz. Davranış sabitlendikten sonra küçük ortak crate ile iki tüketicinin aynı implementasyona bağlanması değerlendirilir; KDE algoritması “iyileştirme” bahanesiyle değişmez.
6. **Publication ters çağrısı.** `plot_publication_profile.rs:135` içindeki `carbon_plot_layout::presentation_profile("publication")["plot_edit"]` çağrısı, ileride core/shared nötr presentation fonksiyonuna yönlendirilir. Sidebar/widget tokenları host adaptöründedir. Şimdi Datenburg çağrısı değiştirilmez; alan adları ve profil davranışı korunur.
7. **Uyumluluk ve veri.** Dokuz capability, gerçek metot adları, JSON şemaları, opak Plot Edit alanları ve Workbook datasheet_state korunur. Saf API wrapper’dan ayrılır; Layout’un PyO3 analiz fonksiyonuna iç çağrısı saf Result API’ye çevrilir. Bu yalnız plan kararıdır. Genel ABI11 Datenburg’a aittir. Kaynak f64/id/gap/sıralama korunur; decimation/downsampling yok. GPU f32 sunumu raw f64 veriyi değiştirmez; bilimsel export CPU kalır.
8. **Dondurma.** Golden JSON ham byte kopyasıdır; içindeki 10 SHA-256 değişmez ve yeniden üretilmez. Hash eşitliği fixture kopyasını doğrular, rasterın yeni core’da geçtiği anlamına gelmez. Aşama 1 kabulü boş core `cargo check`, workspace üyeliği, belge/imza kapsamı ve fixture byte eşitliğidir; Datenburg veya yeni core numerik testleri çalıştırılmaz.
9. **Pencereler.** Bu aşamada desktop uygulaması/pencere yoktur. İleride oluşturulan her main/resizable secondary window için kullanıcı ve uygulama başına normal bounds, position, maximized, splitter/dock durumu kalıcı olur. Minimized/maximized durumda normal bounds korunur; restore mevcut monitör/DPI’da görünür kalır. Startup centering/fixed geometry/unconditional maximize restore’u ezmez; uygulamada persistence doğrulanır.

Açık seçimler: bağımsız birim kataloğu sağlayıcısı; pool sahipliği ve worker varsayılanı; ortak numerik crate’in paket/lisans sahipliği; opsiyonel Workbook ve Qt codec paketlemesi. Bunlar Aşama 1 iskeletini engellemez; yeni kaynak taşıma veya Datenburg entegrasyonu bu commit’in kapsamı değildir.

## Aşama 2 — Karar verildi (14 Kasım 2026)

Yukarıdaki Aşama 1 kapsamı tarihsel kayıttır. Bu bölüm birim/executor/numerik seçimlerini aşağıdaki ölçüde kapatır.

1. **Karar verildi — Birimler.** `units::UnitResolver::temperature_affine` alias ve sıcaklık boyutu denetimini host sağlayıcısına verir; bilinmeyen birim `Error::UnknownUnit`, başka boyut `Error::IncompatibleDimension` döndürür. Core `KelvinAffine` ile finite pozitif scale ve finite offset doğrular, `value * scale + offset` uygular. Celsius/Fahrenheit tablosu veya GraphCalc kopyası yoktur. Test resolver'ı yalnız uydurma birimler kullanır. Gerçek bağımsız katalog sağlayıcısının sahibi açık kalır.
2. **Karar verildi — Çalıştırıcı.** `Executor` core-owned `Arc<rayon::ThreadPool>` tutar. `new(workers)` 1..=8 kabul eder; sınır dışını açık hata ile reddeder. `with_available_workers()` min(available_parallelism, 8), sorgu hatasında 1 kullanır. Host `from_pool(Arc<ThreadPool>)` ile 1..=8 worker'lı havuz enjekte edebilir. Handle paylaşılır; Datenburg global havuzu/thread adı kopyalanmaz. Generic install somut struct metodudur. Kernel içindeki sıralı toplamalar korunur; 1/2/4 worker testinde bağımsız veri kümeleri ordered Rayon collect ile aynı byte çıktıyı verir. Bu, herhangi bir paralel reduction için genel garanti değildir.
3. **Karar verildi — Numerik.** `accurate_numeric.rs` içinden yalnız compensated/mean/lerp ve `plot_distribution.rs` saf kapanımı kopyalandı. KDE 100 noktadır. Hesap gövdeleri değişmedi; yalnız percentile/geometry_json `pub` ve geometry_json hata sınırı ortak `Error` oldu. Eski hata metni `From<String>` ile korunur. Kaynak testleri taşınan kapsamda port edildi; kapsam ve bit karşılaştırma kanıtı STAGE2_VALIDATION.md içindedir. Matematiksel iyileştirme yapılmadı.
4. **Karar verildi — Workbook/Qt codec.** Aşama 2'de dokunulmadı; Python/NumPy/PyO3/Qt/windows core bağımlılığı yoktur. Core `#![forbid(unsafe_code)]` taşır. Desktop/pencere eklenmedi; pencere kalıcılığı kuralı gelecekteki UI işi için geçerlidir.

Açık kalanlar: bağımsız gerçek birim kataloğu sahibi; ortak numerik crate paket/lisans sahipliği; sonraki aşamaların Workbook/Qt codec paketlemesi ve host entegrasyonu. Aşama 2'nin worker sahipliği/varsayılanı artık açık soru değildir.

## Aşama 3a — 14 Kasım 2026

Coordinates/labels/picking/navigation ve paint'in saf hesapları public core
modülleridir. Fallible String/PyResult sınırları ortak Error::Coordinates'a
çevrildi; eski hata metinleri korundu. Infallible/Option API'lere yeni hata
politikası eklenmedi. Serde derive dışında yeni dependency yoktur.

Qt encode_path/marker_picture ve codec'e bağlı tiles/path byte girişleri
ertelendi. Saf encode_path prefix'i nötr elemanlar ve son move indeksi,
clipped_typed_path hesabı kaynak noktaları döndürür. Saf sprite source-over,
marker seçim/sırası ve 100000 eşiği taşındı. Qt opcode/CRC/QDataStream yazımı
core'da yoktur. Kaynak hesap gövdeleri korunmak üzere paint'e yerel Clippy
istisnaları kondu; algoritma değiştirilmedi.

Datenburg dosyalarına yazılmadı, orada build/test/GUI çalıştırılmadı.
Frozen fixture değişmedi. Desktop/pencere işi yoktur. Tam host lifecycle ve
Qt oracle doğrulaması sonraki adaptör aşamasının kapsamındadır.

## Aşama 3b — 14 Kasım 2026

Analiz/metin/PCHIP, eksen planı ve ana grafik geometri kernel'leri core'a alındı.
Layout için JSON analiz girişi PyResult yerine ortak Result kullanır; hata
prefix'i/serde/domain response korunur. Main fallible public girişleri private
String kernel'lerini Error::MainPlot'a eşler; axes Error::Axes, analiz
Error::Analysis kullanır. Infallible yardımcılar yeni hata üretmez.

Axes sıcaklık kataloğunu kopyalamaz; UnitResolver parametresi enjekte edilir.
Affine'nin scale/offset bileşenleri kaynak işlem sırasıyla okunur. Hata Display
metni eski unit_error alanına yazılır. Uyumluluk hostu eski kataloğun hata
metinlerini ve boş birim politikasını korumalıdır; tests-only katalog oracle'ı
CarbonPlot tools altında derlenir. Bağımsız katalog sahipliği açık kalır.

Hesap gövdeleri rustfmt ve belgelenen sınırlar dışında değiştirilmedi.
Kaynak Clippy ifadelerini korumak için analysis collapsible_if, axes
manual_range_contains istisnaları yereldir. Kaynak diğer lint anotasyonları korunur.
PyO3/Qt adaptörü ve layout/scene/science/workbook entegrasyonu ertelidir.
Desktop/pencere eklenmedi. Kanıt: STAGE3B_VALIDATION.md.

## Aşama 3c-1 — 14 Kasım 2026

Retained f64 Scene3D, topology/camera/material, CPU depth raster/pick,
validate_view/raster_plan ve saf binary GPU payload core'a alındı.
JSON girişleri ilk geçişte korundu; String hata metni sınırı korunur.
PyO3 wrapper/anotasyon/GIL/PyBytes core dışında kalır; raster owned Vec<u8>,
GPU `(String, Vec<u8>)` döndürür. Python adaptörü henüz kurulmadı.

Executor sahneye owned clone handle olarak enjekte edilir; `from_json/new`
varsayılan Aşama 2 havuzunu kullanır, `with_executor` paylaşımı sağlar.
Band eşikleri/sayısı, primitive sırası, indexed collect ve depth aritmetiği
değiştirilmedi. Kaynak Clippy ifadeleri yerel istisnalarla korunur.
SHA-256 yalnız test dev-dependency'sidir. Core unsafe yasağı korunur.
Desktop/pencere eklenmedi; Datenburg salt okunur kalır.

## Aşama 3c-2 — 14 Kasım 2026

Bilimsel plan science/{mod,groups,fits,field}.rs olarak core'a alındı.
Public `science::compute_science_plan(&Value, &dyn UnitResolver)` ortak
`Result<Value, Error>` kullanır. Kaynaktaki fit hataları JSON fit_notes,
contour/surface geçersizliği valid/note olarak kalır. Yeni fatal hata yoktur.
Arrhenius sıcaklık katalog çağrısı enjekte edilir; affine işlem sırası ve
hata metni host Display üzerinden korunur. Gerçek katalog core'a girmez.
Beş kaynak Rust testi ve Python saf beklentileri port edildi. Önceden
port edilmiş all_types SD/fit/gap/band/zero-span testleri korunur.
PyO3 Layout/facade, Qt render/export/widget/persistence kapsam dışıdır.
Desktop/pencere eklenmedi. Kanıt: STAGE3C2_VALIDATION.md.

## Aşama 3d — 14 Kasım 2026

LayoutCore ve WorkbookCore saf owned Rust modelleridir. Eski JSON alanları,
serde default/unknown-field politikası, hata metinleri ve işlem sırası korunur.
Restore ve seri ataması parse/validate edilmiş adayın tek seferde atanmasıyla
atomiktir. Main style/view için genel atomiklik eklenmez; eski hata öncesi
request mutasyonları sözleşmenin parçasıdır. Layout hesapları mevcut core
analysis/axes/main_plot/science/scene3d/picking/paint/labels/coordinates'e gider.
Axes/science için UnitResolver parametresi hosttan enjekte edilir.

`presentation::presentation_profile("publication")["plot_edit"]` nötr tek
kaynaktır. Datenburg'un `plot_publication_profile.rs:135` çağrısı sonraki
entegrasyonda bu ifadeye yönlendirilecek; bugün Datenburg değiştirilmedi.
Sidebar widget ölçü/renk tokenları ve `presentation_profile("sidebar")`
adaptörde kalır; host wrapper sidebar'ı yerelde karşılayıp diğer temaları
core'a iletecek. Core sidebar için boş profil döndürür; bu Python sidebar
sözleşmesinin kaldırıldığı anlamına gelmez.

CarbonPlotPoints'in owned noktaları/kaynak indeksleri/row identity verisi
`layout::points::OwnedPoints` oldu. Py<CarbonPlotPoints> listesi, negatif indeks,
slice/IndexError, NumPy alignment/stride, fingerprint, conversion sayacı ve
Python sonuç nesnesi önbelleği hostta kalır. Host JSON/style/view yollarında
kendi fingerprint'ini eskisi gibi geçersiz kılmalıdır. Core retained geometri,
generation, source request ve picking indeksini tutar. Qt path/picture/tiles
byte biçimleri alınmadı; adapter'a nötr path elemanları/tam yollar sağlanır.
SHA-256 screen key hesabı için sha2 artık normal core dependency'sidir.

Workbook menüsü dil bağımsız `(command, enabled)` verir; eski EN/TR/DE
`sheet_tab_menu(id, language)` imzası/etiketleri sonraki wrapper'da korunur.
`datasheet_state: Option<Value>` sürümlü host belgesini opak/kayıpsız saklar;
hostun version alanını yorumlamaz, silmez veya yeniden numaralamaz. Mevcut
Workbook Document şemasına yeni version alanı eklenmez. Undo/redo content
ve state'i birlikte taşır; snapshot history yığınlarını serileştirmez.
Paket şimdilik core altında iki public modüldür; ayrı isteğe bağlı crate
paketlemesi açık kalır. Python/Qt facade entegrasyonu yapılmadı.
Yeni desktop/pencere yoktur. Kanıt ve sınırlar: STAGE3D_VALIDATION.md.

## Aşama 4a — 15 Kasım 2026

carbonplot-py workspace üyesidir; Python modülü carbonplot_native adını taşır.
Core API ve kaynakları değişmedi. Eski Python constructor/metot/getter ve
transport/cache davranışı adaptörde korunur. Qt byte codec gerektiren path,
tiles ve marker_picture metotları eklenmez; ayrı carbonplot-qt-codec beklenir.

Standalone Python kullanımında UnitResolver'ın hostu artık adaptördür.
Yeni bir affine/alias tablosu yazmak yerine mevcut host parser'ının gereken
kapanımı kaynak gövdeleriyle korunur; genel worksheet API'leri alınmaz.
Core katalogsuz kalır. Bu geçici host uygulamasını ortak paket haline getirme
kararı/lisansı açık kalır; çalışma zamanında Datenburg bağımlılığı eklenmez.
Sidebar tokenları ve yerelleştirilmiş workbook etiketleri de adaptördedir.
abi3-py310 kullanılır; yalnız CPython 3.14.10 ile doğrulanmıştır.
Kanıt, paketleme ve bilinçli eksikler: STAGE4A_VALIDATION.md.

## Aşama 4b — 15 Kasım 2026

Qt binary codec ayrı `carbonplot-qt-codec` workspace crate'idir; dependency
yönü py → codec → core. Core mevcut nötr path elemanlarını, clipping ve marker
noktalarını sağlar; Qt opcode/CRC/endianness yazımı codec'te kalır. Qt/PyO3
dependency'si yoktur; unsafe yasaktır. Qt QPIC desteği kaynaktaki 23 sürümüdür;
Qt 6.12'nin yeni 24 biçimi aynı None fallback'ini korur, genişletilmez.
Üç ertelenen Python metodu tamamlandı; markers/stamp gövdeleri değişmedi.
Core/frozen fixture değişmedi. Python test bağımlılıkları yalnız CarbonPlot
venv'inde; Datenburg salt okunur. Desktop/pencere eklenmedi/değiştirilmedi.
Kaynak hash/aralıkları PROVENANCE, byte kanıtı ve ortam STAGE4B_VALIDATION'da.
