# Aşama 4a doğrulama — 15 Kasım 2026

`carbonplot_native`, carbonplot-core üzerinde gerçek PyO3 adaptörüdür.
Dokuz capability export edilir; datenburg_accel adlı modül oluşturulmaz.
Core kaynakları ve frozen fixture değiştirilmedi. Datenburg yalnız okundu;
orada dosya yazma/silme/oluşturma, build, pytest veya GUI çalıştırılmadı.
Mevcut `.pyd` yalnız karşılaştırma için CarbonPlot çalışma dizininden
`python -I` kullanan ayrı süreçlerde dosya konumundan import edildi.

## Uygulanan yüzey

Altı fonksiyon, CarbonPlotLayout/Workbook/Scene3D constructor, metot, getter,
default ve Python hata sınırları korunur. API_CONTRACT.md'nin gerçek kaynak
imzalarından `scripts/extract_py_contract.py` ile türetilen
`tests_py/api_contract.json` 80 sözleşme girdisi içerir: 77 uygulanmış,
aşağıdaki üç Qt girdisi bilinçli olarak eksiktir.

CarbonPlotPoints frozen, module=carbonplot_native; ayrı capability/export
değildir. Core OwnedPoints'e bağlanır. Negatif indeks/slice/IndexError,
source_index/row_identity, her okumada yeni dict ve kaynak/Layout silindikten
sonra sahiplik korunur. Dict/list/tuple/scalar/NumPy dönüşümü, logical stride,
unaligned copy, array nonfinite→null, metadata nonfinite→ValueError, nesting
limiti, arbitrary-precision int, key sırası, SHA-256 fingerprint, Python nokta
nesnesi cache'i ve conversion sayacı adaptördedir. Python::detach, PyRef,
PyBytes, NumPy ve main_points: Vec<Py<...>> yalnız bu crate'tedir.

Publication profili core'a gider; sidebar tokenları ve EN/TR/DE workbook menü
etiketleri adaptördedir. Axis/science UnitResolver kullanır. Kaynak hata
metinleri, alias/prefix/compound-unit yorumları ve to_base(1)-to_base(0)
aritmetiğini korumak için host unit parser'ının gereken bağımlılık kapanımı
`unit_catalog.rs` içinde tutulur. Kalan 19 fonksiyonun gövdeleri kaynak SHA-256
ve rustfmt/token eşitliğiyle denetlenir; worksheet header/conversion/
stress-strain API'leri, CatalogScope setter'ı ve GraphCalc motoru alınmadı.
Yeni/elle yazılmış sıcaklık tablosu yoktur. Core katalog içermez; bağımsız
Python modülü Datenburg'u çalışma zamanı dependency'si olarak import etmez.
Ortak host parser paketi hâlâ açık iştir (DECISIONS.md).

## Eksik ve ertelenen metotlar

| Metot (CarbonPlotLayout) | Sonraki aşama |
|---|---|
| main_plot_path | Qt QPainterPath/QDataStream encode_path; carbonplot-qt-codec |
| main_plot_tiles | Qt path byte çıktısı; carbonplot-qt-codec |
| main_plot_marker_picture | QPicture/QPIC template codec; carbonplot-qt-codec |

Bu üç metotta placeholder veya farklı türde saf core çıktısı sunulmaz.
main_plot_markers gerçek NumPy float64 N×2 döndürür; main_plot_marker_stamp
saf sprite compositing olduğu için uygulanmıştır. 3D raster RGBA bytes,
GPU payload metadata string + bytes döndürür. Qt decode/pixel/font/export ve
widget testleri çalıştırılmadı. Desktop pencere oluşturulmadı/değiştirilmedi;
pencere persistence uygulaması gerektiren değişiklik yoktur.

## Ortam ve derleme

Windows x86_64-pc-windows-msvc; rustc/cargo 1.96.0, PyO3 0.28.3,
numpy Rust crate 0.28.0, sha2 0.10.9, NumPy Python 2.5.4, pytest 9.2.0.
Makinenin Python'u ve Datenburg `.venv/Scripts/python.exe`, ayrı `-I`
süreçlerinde **CPython 3.14.10**, MSC v.1944, AMD64 olarak doğrulandı.
Datenburg pyvenv.cfg'deki 3.14.0 oluşturma kaydı güncel runtime değildir.

Maturin kurulu değildi; wheel üretilmedi. Windows'ta `scripts/build_py.ps1`
debug/release DLL derleyip
`C:/test/test_carbonplot/temp_test_x/python_native_x/carbonplot_native.pyd` üretir.
PyO3 abi3-py310 etkindir; yalnız mevcut CPython 3.14.10'da test edildi.
NumPy runtime dependency'sidir; başka sürümlerde uyumluluk iddiası yoktur.
pyproject.toml maturin wheel üretimine hazırdır. extension-module özelliği
wheel/.pyd build'ine özeldir; workspace testleri normal Python link'i kullanır.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build_py.ps1
$venv = 'C:/test/test_carbonplot/temp_test_x/stage4_python_env_x'
python -m venv --system-site-packages $venv
& "$venv/Scripts/python.exe" -m pip install pytest==9.2.0
& "$venv/Scripts/python.exe" -m pytest tests_py -q
```

Yerel execution policy doğrudan .ps1 çağrısını reddetti; yalnız çağıran süreçte
Bypass kullanıldı, makine ayarı değiştirilmedi. İlk release derlemesinde
rustc STATUS_ACCESS_VIOLATION verdi; aynı komutun yeniden koşusu ve son
release build/test geçti. Derlenemeyen adaptör yoktur.

## Kontroller

| Komut / kontrol | Sonuç |
|---|---|
| cargo test --workspace | PASS; 101 core testi, adapter 0 unit, doc-test 0 |
| cargo test --workspace --release | PASS; aynı 101 core testi |
| cargo clippy --workspace --all-targets -- -D warnings | PASS |
| cargo fmt --check | PASS |
| scripts/build_py.ps1 -Debug ve release | PASS; import edilebilir .pyd |
| target/py-env/Scripts/python -m pytest tests_py -q | PASS; 165/165, skip yok |
| python scripts/extract_py_contract.py --check | PASS; 80 kaynak sözleşme girdisi |
| python scripts/check_py_sources.py | PASS; 9 transport + 19 host parser gövdesi, kaynak SHA-256 |
| verify_sources.py + extract_stage3a/3b/3c1/3c2/3d.py --check | PASS; önceki kaynak/gövde/fixture denetimleri |
| cargo tree -p carbonplot-core --edges normal | PyO3/NumPy/Qt yok |
| git diff --check | PASS |

Python dağılımı: 81 capability/imza/getter/eksik-metot kontrolü, 64 port edilmiş
Qt'siz transport vakası, 9 ek sahiplik/hata/fingerprint/bilimsel davranış
vakası, 10 golden ve 1 ayrı süreçte karşılaştırma testi. Transport portunda
Qt PlotConfig import'u explicit native config ile değişti; Qt path/picture/
rect oracle testleri alınmadı. Tüm 13 chart mode cache'i, JSON/direct scalar
türü eşitliği, rename/style/view invalidation, marker seçimi, large/empty/
nonfinite/strided/unaligned/signed-zero kaynaklar kapsanır. Ek testler lifetime,
fresh dict/readonly noktalar, ters slice/hatalar, float32/2D/unsupported değer
reddi, nesting limiti, büyük int, NaN payload bit değişimi ve SD/SE/CI95/
Arrhenius saf beklentilerini kapsar.

Frozen fixture SHA-256:
`4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`.
Python özgün _matrix formül/işlem sırasıyla 760×500 raster **10/10**;
core debug/release **10/10 × 1/2/4/8 worker** geçti. Golden değiştirilmedi.

## Mevcut Datenburg uzantısıyla karşılaştırma

Sabit karşılaştırma referansı
`C:/test/test_carbonplot/test_assets/carbonplot/oracles/2026-11-14/datenburg_accel.cp314-win_amd64.pyd`.
Farklı bir referans için `DATENBURG_EXTENSION` kullanılabilir.
SHA-256: `685f7428e4308ab90546a78f65bcc2d75e3527aae230b8832864ab64d68a9b6c`.
Seed **473**, 32 dizi, **2.713 karşılaştırma, sıfır fark**.
Özgün makine çıktısı
`C:/test/test_carbonplot/test_assets/legacy_validation_archives/stage4-comparisons/stage4a_comparison.json`
altında. Sonraki Windows koşuları `C:/test/test_carbonplot/temp_test_x/python_comparison_x`
altına yazar. Probe ve harness `tests_py/comparison_probe.py` ile `tests_py/test_comparison.py` dosyalarındadır.
Oracle bulunmayan makinelerde yalnız bu test gerekçeli skip olur.

JSON sonuçları parse/anahtar sıralama/tolerans uygulamadan tam string olarak
karşılaştırılır. Python dict/list/tuple türü ve sırası, float hex (signed-zero
dahil), NumPy dtype/shape/değerleri, lazy point metadata, exception sınıfı ve
tam hata metni karşılaştırılır. Binary GPU/raster çıktıları uzunluk+SHA-256
ile karşılaştırılır. Constructor ve ertelenmeyen tüm callable imzalar iki
uzantıdan inspect.signature ile karşılaştırılır.

Kapsam: 13 main chart mode, render/cache/mutation/style/rename/view,
grid/tick/markers/pick/screen key, analyze/parse/heatmap/zoom/coordinates,
legend/label/sidebar/publication, layout restore/grid/swap, workbook
snapshot/history/restore/menu/range, scene camera/frame/raster/pick/GPU/
labels/navigation; 20 unit label/compound/dimension vakası ve extraction
hataları. Genel eşdeğerlik iddiası değildir. Plot Edit/assignment'ın bütün
kombinasyonları Python probe'unda tekrar taranmadı; önceki core test/oracle
kapsamı korunur. Yeni object/series kimlikleri zaman/process içerdiğinden
bağımsız iki üretimin aynı string olması beklenmez; normalize edilmez.

İlk probe menü literal'lerinde dosya yazımından gelen encoding farkını buldu;
kaynak TR/DE literal'leri düzeltilip tüm karşılaştırmalar yeniden geçti.
Core API eksiği çıkmadı; core'da istisnai değişiklik yapılmadı.
Açık işler: üç Qt codec metodu, ortak host unit parser paketinin sahibi/lisansı,
maturin wheel ve farklı Python sürümlerinde paket uyumluluk matrisi.
