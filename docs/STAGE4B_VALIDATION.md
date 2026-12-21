# Aşama 4b doğrulama — 15 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

`carbonplot-qt-codec` workspace üyesidir; saf Rust, `#![forbid(unsafe_code)]`,
Qt/PyO3/NumPy bağımlılığı yoktur. Bağımlılık yönü py → codec → core'dur.
Core dosyaları ve frozen fixture değişmedi. Datenburg'a yazılmadı; orada
build/test/GUI çalıştırılmadı. Mevcut uzantı yalnız CarbonPlot çalışma
dizininden `python -I` ile ayrı süreçlerde dosya konumundan import edildi.

## Tamamlanan yüzey

- Codec: `encode_elements`, `encode_path`, `path`, `typed_path`,
  `clipped_typed_path`, `tiles`, `marker_picture`.
- Core'un mevcut nötr `(kind, [x,y])` elemanları/son move indeksi ve owned
  kaynak noktaları kullanılır. Clipping ve marker seçim hesabı core'da kalır.
  QDataStream big-endian alanları, QPIC opcode/geometry/CRC codec'tedir.
- Python: `CarbonPlotLayout.main_plot_path` → bytes;
  `main_plot_tiles` → None veya list[(float,float,bytes)];
  `main_plot_marker_picture` → None veya bytes. Kaynak imzaları/default ve
  `No main scene` / `No native path` hata metinleri korunur.
- `main_plot_markers` (NumPy float64 N×2) ve `main_plot_marker_stamp`
  Aşama 4a'da zaten vardı; gövdeleri değiştirilmedi, yeniden karşılaştırıldı.
  Sözleşmedeki 80 girdinin tamamı uygulanmıştır; eksik metot **yoktur**.

## Çalıştırılan kontroller

Komutlar `D:\MySoftware\CarbonPlot` altında PowerShell'den çalıştırıldı.
Windows x86_64-pc-windows-msvc; rustc/cargo 1.96.0.

| Komut | Sonuç |
|---|---|
| `cargo test --workspace` | PASS: core 62 unit + 39 integration, codec 1 equivalence; toplam 102 test |
| `cargo test --workspace --release` | PASS: aynı 102 test |
| `cargo clippy --workspace -- -D warnings` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo fmt --check` | PASS |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build_py.ps1` | PASS: release `target/python/carbonplot_native.pyd` yeniden üretildi |
| `target/py-env/Scripts/python.exe -m pytest tests_py -q` | PASS: **229 passed**, skip yok |
| `python tools/equivalence/extract_stage4b.py --check` | PASS: altı kaynak hash'i, codec ve bağımsız kaynak oracle dilimleri |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage4b` | PASS: 24.711 karşılaştırma |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage4b` | PASS: aynı 24.711 karşılaştırma |
| `python tools/equivalence/verify_sources.py` | PASS: önceki kaynak gövdeleri ve frozen fixture hash/byte eşitliği |
| `python scripts/check_py_sources.py` | PASS: 9 transport + 19 host catalog gövdesi |
| `python scripts/extract_py_contract.py --check` | PASS |
| `python tools/equivalence/extract_stage3a.py --check` (3b/3c1/3c2/3d için de) | Beşi PASS |
| `cargo tree -p carbonplot-qt-codec --edges normal` | Qt/PyO3/NumPy yok |
| `git diff --check` | PASS |

Core golden: debug ve release **10/10 × 1/2/4/8 worker**; Python **10/10**.
Frozen dosya SHA-256 değişmedi:
`4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`.
Kaynak paint dosyasındaki tek unit test `stamp_composites_in_order_and_clips`
zaten Aşama 3a'da core'a taşınmıştı; her iki workspace koşusunda geçti.
Qt codec bölümünde başka kaynak Rust unit testi yoktur.

## Python ortamı ve yeniden üretim

Yorumlayıcı: **D:\MySoftware\CarbonPlot\target\py-env\Scripts\python.exe**.
CPython **3.14.10**, MSC v.1944, AMD64.
Taban yorumlayıcı:
`C:\Users\Ahmet Serdar\AppData\Local\Programs\Python\Python314\python.exe`.
Varsayılan Python'da pytest yoktur. Aşama 4a'dan mevcut, CarbonPlot içinde
`python -m venv --system-site-packages target/py-env` ile oluşturulmuş ortam
kullanıldı. `target/` .gitignore kapsamındadır. Pytest 9.2.0, önceki aşamada
`target/py-env/Scripts/python -m pip install pytest` ile kurulmuştur;
bulunduğu dosya `target/py-env/Lib/site-packages/pytest/__init__.py`.
NumPy 2.5.4 taban site-packages'den bulunur.

Windows'ta bu koşuyu tekrarlamak için [Aşama 4a](STAGE4A_VALIDATION.md)
belgesindeki `_x` sanal ortamını oluşturun ve doğrulanan Qt sürümlerini kurun.

```powershell
$venv = 'C:/test/test_carbonplot/temp_test_x/stage4_python_env_x'
& "$venv/Scripts/python.exe" -m pip install PyQt6==6.12.1 PyQt6-Qt6==6.12.0 PyQt6-sip==13.13.1
& "$venv/Scripts/python.exe" -m pytest tests_py -q
```

PyQt6 6.12.1, Qt 6.12.0, PyQt6-sip 13.13.1.
Datenburg ortamına paket kurulmadı, ortamı değiştirilmedi.
QPainterPath/QDataStream decode ve QPicture kayıt/setData kullanıldı;
QApplication, pencere veya piksel render oracle çalıştırılmadı.
Qt 6.12 varsayılan QPIC 24 üretir; kaynak codec yalnız **23** kabul eder.
Desteklenen format testinde `QPicture(23)` kullanılır; QPIC 24 aynı girdide
her iki uzantıda None döndürür. Format desteği genişletilmedi.
İlk test koşusu bu format farkını ve ters DPR hesabındaki test varsayımını
gösterdi; yalnız test kurulumu/expectation düzeltildi, üretim semantiği değişmedi.

## Byte özdeşliği kanıtı

Rust: `extract_stage4b.py`, SHA-256 ile sabitlenmiş orijinal paint 82–292
satırlarını bağımsız oracle'a çıkarır; orijinal mapping/clipping/encoding
hesabı bu oracle'da korunur. Üretim gerçek codec/core dependency'sinden çağrılır.
Seed `0x434152424f4e0004`, 2.048 tur: path/typed/encode/clipped byte'ları,
JSON path girişi, dört marker shape, mutasyona uğramış QPIC, 64 yoğun monoton
ve 64 ters tile girdisi, dört DPR, empty/gap/duplicate/signed-zero/raw nonfinite
girdiler. **24.711 tam Vec<u8>/Option karşılaştırması, sıfır fark**.
Kaynak→üretim sınır uyarlamaları PROVENANCE.md'dedir.

Python: `tests_py/qt_comparison_probe.py`, mevcut Datenburg `.pyd` ve yeni
`.pyd` için ayrı `-I` süreçlerinde çalışır; pickle üzerinden tam bytes taşınır.
Karşılaştırma hash/tolerans kullanmaz. Float hex, NumPy dtype/shape/tobytes,
tuple/list ayrımı, imza ve exception sınıfı/tam hata metni de eşittir.
Seed 474, **1.276 karşılaştırma, 973 tam byte tamponu, sıfır fark**:

| Tampon ailesi | Sayı |
|---|---:|
| Native path | 426 |
| Legacy JSON path | 96 |
| QPIC marker picture | 120 |
| Dense tile path | 273 |
| Dense complete path | 4 |
| Stamp | 2 |
| Fractional QPIC (NumPy seed 92) | 8 |
| Marker NumPy verisi (normal/dense/fractional) | 44 |

13 mode, monoton/geri dönen/gap kaynaklar, clip None/0/10/negative/NaN/inf,
geçersiz path indeksleri, boş scene, QPIC 23/24/unknown/mismatched shape,
20.000 noktalı tiles × DPR 1/1.25/1.5/2, marker stamp 5.000/99.999/100.000/
120.000 ve hatalı sprite boyutu kapsanır. Ayrı davranış testinde 1.000.000
marker'ın stamp çıktısı ve tam çözünürlüklü marker sayısı da doğrulanır.
Özgün makine kanıtı
`C:/test/test_carbonplot/test_assets/legacy_validation_archives/stage4-comparisons/stage4b_comparison.json`
altında. Sonraki Windows koşuları `C:/test/test_carbonplot/temp_test_x/python_comparison_x` altına yazar.

Sabit karşılaştırma referansı
`C:/test/test_carbonplot/test_assets/carbonplot/oracles/2026-11-14/datenburg_accel.cp314-win_amd64.pyd`.
SHA-256: `685f7428e4308ab90546a78f65bcc2d75e3527aae230b8832864ab64d68a9b6c`.
Önceki Python comparison testi ayrıca **2.713 karşılaştırma, sıfır fark** geçti.

## Kalan işler ve sınırlar

Aşama 3a'da ertelenen Qt byte girişlerinin tamamı taşındı; bu aşama kapsamında
eksik metot yoktur. Pixel/QImage, canvas/widget/backing-store/cache/hover,
font/DPR render, export ve Qt sequential sprite görsel oracle'ları Datenburg'da
kalır (INVENTORY). Native million-marker sonucu taşındı; platforma bağlı
`<1 saniye` performans kapısı bu doğruluk testinin parçası değildir.
Yeni pencere oluşturulmadı/değiştirilmedi; pencere kalıcılığına etkisi yoktur.
Genel/platformlar arası eşdeğerlik iddiası yoktur. Önceden açık ortak unit
parser paket sahipliği/lisansı ve wheel/Python sürüm matrisi işleri sürer.
