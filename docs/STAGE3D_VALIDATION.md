# Aşama 3d doğrulama — 15 Kasım 2026

> Not: `tools/equivalence` doğrulama çalışma alanı kaldırıldı; bu belgede adı geçen betikler ve `*_original.rs` dosyaları `c9d18d6` commit'inin git geçmişinde durur. CI'da hâlâ kullanılan `stage4b_original.rs`, `crates/carbonplot-qt-codec/tests/support/` altına taşındı.

LayoutCore, WorkbookCore ve nötr publication profili carbonplot-core'a taşındı.
Kaynak inceleme/hash tarihi 14 Kasım; son doğrulama 15 Kasım 2026.
Datenburg yalnız okundu: orada dosya yazma/silme/oluşturma, build/test/GUI
veya Python host import'u yapılmadı. Tüm oracle/build çıktıları CarbonPlot'ta.
Aşağıdaki sınırlı senaryolarda fark bulunmadı; tüm girdiler/platformlar veya
Python/Qt uçtan uca davranışı için eşdeğerlik iddiası değildir.

Ortam: Windows x86_64-pc-windows-msvc, rustc/cargo 1.96.0;
serde 1.0.229, serde_json 1.0.154, rayon 1.12.0, sha2 0.10.9.
JSON float_roundtrip/arbitrary_precision/preserve_order/raw_value korunur.
Ana Cargo.lock değişmedi; oracle Cargo.lock sha2 kapanımını ekler.

## Kontroller

Komutlar CarbonPlot kökünden çalıştırıldı.

| Komut | Sonuç |
|---|---|
| `cargo test -p carbonplot-core` | PASS; 62 unit + 7 stage3a + 9 stage3b + 11 stage3c1 + 4 stage3c2 + 8 stage3d = 101; doc-test 0 |
| `cargo test -p carbonplot-core --release` | PASS; aynı 101 test |
| `cargo clippy -p carbonplot-core -- -D warnings` | PASS |
| `cargo clippy -p carbonplot-core --all-targets -- -D warnings` | PASS |
| `cargo fmt --check` | PASS |
| `python tools/equivalence/extract_stage3d.py --check` | PASS; üç Rust ve altı Python source hash'i, source-derived production/oracle dilimleri |
| `python tools/equivalence/verify_sources.py` | PASS; eski gövdeler ve frozen fixture hash/byte eşitliği |
| `python tools/equivalence/extract_stage3a.py --check` | PASS |
| `python tools/equivalence/extract_stage3b.py --check` | PASS |
| `python tools/equivalence/extract_stage3c1.py --check` | PASS |
| `python tools/equivalence/extract_stage3c2.py --check` | PASS |
| `cargo run --locked --manifest-path tools/equivalence/Cargo.toml --bin stage3d` | Debug PASS; aşağıdaki çıktı |
| `cargo run --locked --release --manifest-path tools/equivalence/Cargo.toml --bin stage3d` | Release PASS; aynı çıktı |
| `cargo tree -p carbonplot-core --edges normal` | serde/serde_json/rayon/sha2 kapanımı; PyO3/numpy/Qt/windows yok |
| `git diff --check` | PASS |

```text
PASS: seed=0x434152424f4e030d; 10176 result/string comparisons; 1344 atomic rejection cases; 64 layout/workbook sequences; zero mismatches
```

Sayaçlar vaka/sonuç gruplarıdır; tekil alan/float sayısı değildir. 1344 ret
vakası karşılaştırmaların alt kümesidir, ayrı 1344 eşdeğerlik sonucu değildir.

## Oracle yöntemi ve kapsamı

`extract_stage3d.py` hash-pinned kaynak dilimlerini CarbonPlot altında ayrı
oracle olarak derler. Orijinal Layout/Workbook sınıflarından PyO3 import/
attribute/exception tokenları çıkarılır; hata sınırı Result<T,String> olur.
Domain hesap gövdeleri, JSON parse/serialize sırası, recipe varsayılanları,
validation ve clone/commit akışı korunur. Üretim çağrıları gerçek core crate
dependency'sine gider; oracle üretim LayoutCore/WorkbookCore'u çağırmaz.

İki tarafın analysis/axes/main/science/scene3d/coordinates bağımlılıkları daha
önce kaynakla doğrulanmış core modülleridir; bu aşama o kernel'leri yeniden
bağımsız oracle olarak derlediği iddiasında değildir. Eski extraction kontrolleri
ayrıca geçer. Oracle profil modülü sidebar dahil özgün fonksiyonu içerir;
production karşılaştırması publication ve unknown temayı kapsar. Sidebar
üretime alınmadığı için onun eşitliği iddia edilmez. Menu oracle'ı dil bağımsız
komut/enabled sınırına çevrilir; yerelleştirilmiş etiketler çalıştırılmaz.

Xorshift64 seed `0x434152424f4e030d`, 64 dizide legend boyutu, tick step/
subdivision, Plot Edit chart mode, seçili legend sırası ve opak host state
version değerlerini değiştirir. Her dizide panel enable/add/select/grid/
swap/remove, recipe save/restore ve snapshot string round-trip; tekli assignment
ve yeni panele batch assignment/stale expected; disabled/Y2/shared-X aktarımı;
legend key/order/size/drag; publication profile; Plot Edit config/apply/zero/
ticks/range; workspace snapshot ve binding draft/commit/remove/shared vardır.
Main JSON snapshot/grid/tick/view/JSON style/Value style 11 chart mode'da geçer.
Snapshot ve diğer JSON sonuçları alan sırası dahil tam String eşitliğiyle,
hatalar Result Err içindeki tam string ile karşılaştırılır; tolerans yoktur.

Ayrı atomik ret seti her dizide 21 vaka içerir: bozuk/null/eksik layout JSON;
version, missing active, duplicate panel id, yetersiz grid, invalid chart,
legend size, view bounds ve annotation; boş/out-of-range/duplicate assignment
indices; workbook missing active, duplicate id/name, kısa row/column sınırları,
unknown document field ve boş sheet listesi. Her başarısız işlemden sonra
önceki snapshot string'i değişmemiş olmalıdır. Geçerli restore aynı document'i
yeniden verir; workbook history serileştirilmediği için can_undo/can_redo
restore'da kaynak davranışıyla temizlenir.

Yeni object id zaman/process/counter içerir. Oracle sabit mevcut id ile commit
eder; bağımsız iki yeni id'nin aynı string olması beklenmez ve normalize
edilerek eşitlik uydurulmaz. Kimlik algoritması önceki coordinates gövde
denetimindedir; kaynak layout testleri yeni commit kimliği/legacy korunmasını
ayrıca sınar. Yeni seed Python RNG tariflerinin yerine sunulmaz.

Tam PyO3 extension derlenmedi: Python/NumPy/Qt adaptörleri core kapsamı
dışındadır. Derlenemeyen saf Layout/Workbook domain kernel'i yoktur; alternatif
kanıt source hash/gövde denetimi ve standalone saf oracle'dır. Retained.rs
owned transport sınırının elle uyarlanan kısmıdır; bu dosyanın bütünü için
source-body birebirlik iddiası yoktur. Integration testi prepare_render tam
result/path, pick, marker ve nötr path sonuçları, cache revision/reuse, rename
ve boş source invalidation'ını mevcut core kernel'leriyle karşılaştırır.
Bu kontrol Python fingerprint/nesne ömrü veya Qt byte/pixel parity kanıtı değildir.

## Parçalı aktarım ve testler

Workbook → layout model → policy/main sınırları olarak taşındı; her parçadan
sonra cargo test çalıştırıldı. Ara koşularda 82 ve 93 test çalıştı; ilk
koşunun doc-test aşaması eşzamanlı kaynak düzenlemesi yüzünden başarısız oldu.
Erken slice/import hataları düzeltildi; başka bir ara koşu çalışan Windows
test exe'si nedeniyle LNK1104 verdi.
Koşu kapatılıp sıralı yeniden çalıştırıldı. Son debug/release koşuları 101/101.
Clippy all-targets'ın test modülü sonrası Default uyarısı Default impl'i testten
önceye alınarak düzeltildi; son iki Clippy komutu uyarısızdır.

11 layout + 3 workbook kaynak Rust testi port edildi. Sekiz integration testinin
alt vakaları ve altı Python dosyasının native/UI ayrımı INVENTORY'de kayıtlıdır:
aynı adlı batch takası ve atomiklik; private-X/numeric-categorical uyumsuzluk;
legend/title/save/restore; range owner/color/draft/overlap; sheet kimliği,
history/dimension/opaque host state; sparse pivot × iki orientation × dört
normalization; owned point gap/source/row identity; retained main entegrasyonu.
Dil etiketleri yerine command/enabled kontrol edilir; UI testleri taşınmış
gibi sayılmaz. Kaynak yolu/satır/SHA-256: PROVENANCE.md ve kod yorumları.

Frozen `fixtures/carbon_plot_3d_raster_golden.json` değiştirilmedi/üretilmedi:
SHA-256 `4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943`.
Önceki **10/10 raster golden × 1/2/4/8 worker**, debug ve release geçti.

## Ertelenenler ve açık işler

PyO3/NumPy transport, Py<CarbonPlotPoints> main_points/slice/exception/GIL,
Python fingerprint/conversion sayacı/nesne cache'i; sidebar widget tokenları;
yerelleştirilmiş menu etiketleri; Qt path/QPicture/tiles codec, font/painter/
export/widget/settings ve pencere persistence testleri hostta kaldı.
Transport'tan yalnız OwnedPoints veri/kimlik modeli ayrıldı; tam transport
modülü taşınmadı. Core `#![forbid(unsafe_code)]` korunur; yeni pencere yoktur.

Publication ters bağı artık nötr core fonksiyonuyla çözülebilir. Datenburg
`plot_publication_profile.rs:135` sonraki entegrasyonda presentation modülüne
yönlenecek; bu aşamada o dosya değiştirilmedi. Eski Python metot adları,
default'lar ve getter'lar sonraki wrapper'da korunacak; eksiksiz core/adaptör
yönlendirme tablosu API_CONTRACT'tadır. Bağımsız gerçek birim kataloğu sahibi,
ortak paket/lisans, isteğe bağlı Workbook paketlemesi ve host facade açık kalır.
