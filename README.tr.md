# CarbonPlot

[English](README.md) · [Son sürüm](https://github.com/aserdargl/CarbonPlot/releases/latest) · [MIT](LICENSE)

**CarbonPlot, bilimsel grafikler için geliştirilmiş bir Rust kütüphanesidir.** Ölçüm verilerini ve grafik ayarlarını alır, eksenleri ve çizilecek serileri hazırlar. Kullanıcı bir noktayı seçtiğinde o noktanın kaynak verisine ulaşabilir. Uygulama, yakınlaştırma ve paneller arası geçiş sırasında seri verilerini bellekte tutabilir.

![CarbonPlot ile çizilen, aynı frekansta ve farklı hızlarda sönümlenen iki salınım](docs/oscillations.png)

İki eğri aynı yer değiştirme değerinden başlıyor. İkinci saniyeden sonra turuncu eğrinin tepe değerleri 0,2 mm’nin altında kalıyor. [Örnek kod](tools/headless_2d/examples/oscillations.rs), her biri 1.201 noktadan oluşan iki yapay sinyali üretip çiziyor.

## Bir Rust projesine ekleme

Güncel kararlı Rust sürümünü kullanın. Çekirdek kütüphane Python, Qt veya Datenburg kurulumu gerektirmez. GitHub üzerinden dağıtılan 0.2.0 sürümünü ve örnekte kullanılan JSON yardımcısını Cargo projenize ekleyin.

```sh
cargo add carbonplot-core --git https://github.com/aserdargl/CarbonPlot --tag v0.2.0
cargo add serde_json
```

Bu [örneği](crates/carbonplot-core/examples/xy.rs) `src/main.rs` dosyasına kaydedip `cargo run` komutunu çalıştırın.

```rust
use carbonplot_core::main_plot;
use serde_json::json;

fn main() -> carbonplot_core::Result<()> {
    let request = json!({
        "config": { "plot_type": 0, "title": "Displacement" },
        "entries": [{
            "id": "sensor-a", "name": "Sensor A", "kind": "series",
            "x": [0.0, 0.5, 1.0, 1.5],
            "y": [0.0, 1.0, 0.4, -0.2],
            "style": { "line_width": 2.0 }
        }]
    });
    let plot = main_plot::prepare(&request)?;
    println!("{plot:#}");
    Ok(())
}
```

JSON çıktısında `supported` değeri `true` olur. Kartezyen grafik geometrisini `result.main_scene`, ölçüm noktalarını `result.analysis.series`, grafik ayarlarını ise `result.recipe` altında görebilirsiniz. İkinci bir sensörü karşılaştırmak için `entries` dizisine kendi X ve Y değerleriyle yeni bir seri ekleyin. Görünen adlar aynı olsa bile her seriye ayrı bir kimlik verin.

## Tip güvenli sayısal veri

Depo kökünde `cargo run --locked -p carbonplot-core --example science` komutunu çalıştırın. [Örnek](crates/carbonplot-core/examples/science.rs), X ve Y değerlerini `&[f64]` olarak alır. `Chart::from_plot` veriyi doğrudan çizer. Nokta ayrıntılarını JSON olarak almak için `PlotRequest::snapshot` kullanın.

0.2.0 sürümü çizgi, nokta, işaretçili çizgi, çubuk ve doğru uydurmalı nokta grafiklerini kapsar. Geliştirme sürümü kutu, keman, histogram ve ortalama grafiklerini, seri başına rengi, hata çubuklarını, logaritmik eksenleri ve eksik değerlerde boşluk bırakmayı ekler. Henüz yayımlanmayan değişiklikler [değişiklik günlüğünde](CHANGELOG.md) listelenir.

İsteğe bağlı birim kataloğu ve NumPy desteği [mimari belgesinde](ARCHITECTURE.md), örnek ve test komutları [katkı rehberinde](CONTRIBUTING.md) yer alır.

## Hangi modülü kullanmalıyım?

| Amaç | Modül | Özellikler |
|---|---|---|
| Grafik hazırlama | [main_plot](crates/carbonplot-core/src/main_plot.rs) | Grafik sınırları, sahne geometrisi, işaretçiler ve görünüm güncelleme |
| Etkileşimli çizim | [layout](crates/carbonplot-core/src/layout) ve [navigation](crates/carbonplot-core/src/navigation.rs) | Çoklu paneller, bağlantılı eksenler, alan seçerek yakınlaştırma ve nokta seçimi |
| Ölçüm analizi | [science](crates/carbonplot-core/src/science) ve [uncertainty](crates/carbonplot-core/src/uncertainty.rs) | Tekrarlı ölçümlerin istatistikleri, güven aralıkları, eğri uydurma ve hata çubukları |
| Izgara verisi | [field](crates/carbonplot-core/src/field.rs) | Isı haritası hücreleri, değer aralığı, dolgulu kontur bantları ve eş değer eğrileri |
| Alanlar ve yüzeyler | [paint](crates/carbonplot-core/src/paint) ve [Scene3D](crates/carbonplot-core/src/scene3d/api.rs) | Isı haritaları, eş değer eğrileri, kamera hareketleri, piksel görüntüsü ve derinliğe göre seçim |
| Çalışma kitapları | [workbook](crates/carbonplot-core/src/workbook) | Hücre aralıkları, veri serileri, sayfa durumu ve toplu düzenleme |

## Pencere açmadan grafik üretme

![Sekiz panel: boşluklu çizgiler, logaritmik eksenlerde hata çubukları, kutu, keman, ortalama ve standart sapma, histogram, ısı haritası ve kontur](docs/gallery.png)

[Deneysel 2B çizim aracı](tools/headless_2d); XY, istatistik, ısı haritası ve kontur grafiklerini doğrudan sayısal sütunlardan çizer ve tek sayfada birleştirir. Yukarıdaki görseli [galeri örneği](tools/headless_2d/examples/gallery.rs) üretir. Depo kökünde aşağıdaki komutu çalıştırırken yazı tipi yolunu bilgisayarınızdaki bir TrueType dosyasıyla değiştirin. Windows’ta `C:/Windows/Fonts/arial.ttf` kullanabilirsiniz.

```sh
cargo run --locked --manifest-path tools/headless_2d/Cargo.toml --example oscillations -- "/path/to/font.ttf" "./output"
```

Örnek, çıktı klasörüne `oscillations.png`, `oscillations.svg` ve `oscillations.pdf` dosyalarını yazar. Vektör dosyalarında harfler eğrilerle temsil edilir. Bu araç çekirdekteki grafik türlerinin bir bölümünü destekler.

## Python’dan çizim

[carbonplot paketi](crates/carbonplot-plot) geliştirme sürümünde yer alır, hazır wheel dosyası henüz yayımlanmadı. Rust kuruluysa depo kökünden derleyebilirsiniz.

```sh
python -m pip install ./crates/carbonplot-plot
```

```python
import carbonplot as cp

cp.plot([0, 1, 2], [0, 1, 4], title="Kareler").save("kareler.png")
```

## Entegrasyon ve testler

```sh
cargo run --locked -p carbonplot-core --example xy
cargo test --locked -p carbonplot-core -p carbonplot-qt-codec
cargo doc --locked -p carbonplot-core --no-deps
```

- [carbonplot-py](crates/carbonplot-py), PyO3 ve NumPy aracılığıyla `carbonplot_native` modülünü sunar. Tüm çalışma alanını derlemek için uyumlu bir Python ortamı gerekir. [Windows derleme betiği](scripts/build_py.ps1) ve [bakım komutları](docs/MAINTENANCE.tr.md) depoda yer alır.
- [carbonplot-qt-codec](crates/carbonplot-qt-codec) Qt ile veri alışverişini sağlar. Pencere ve kullanıcı etkileşimlerini ana uygulama yönetir.
- [RustMath](https://github.com/aserdargl/RustMath) matematiksel ifadelerden örnek noktalar ve CarbonPlot istekleri üretebilir. Birlikte kullanırken RustMath’in sabitlediği CarbonPlot sürümünü kontrol edin.
- 0.x sürümlerinde API değişebilir. Kasım 2026 tarihli Datenburg eklentisiyle yapılan bir Python karşılaştırma testinde `tight_bounds` gibi alanlarda ve hata metinlerinde fark görüldü. Eski entegrasyonu güncellerken çıktı biçimini kontrol edin.

## Lisans

CarbonPlot [MIT lisansıyla](LICENSE) yayımlanır. Deneysel çizim aracının yazı karakterlerini işleyen algoritması FreeType ekibinin çalışmalarından yararlanır. Ayrıntılar [çizim aracı belgesinde](tools/headless_2d/README.md) bulunur. Yazı tipini kullanıcı sağlar.
