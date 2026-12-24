# CarbonPlot

[English](README.md) · [Son sürüm](https://github.com/aserdargl/CarbonPlot/releases/latest) · [MIT](LICENSE)

**CarbonPlot, bilimsel grafikler için geliştirilmiş bir Rust kütüphanesidir.** Ölçüm verilerini ve grafik ayarlarını alır, eksenleri ve çizilecek serileri hazırlar. Kullanıcı bir noktayı seçtiğinde o noktanın kaynak verisine ulaşabilir. Uygulama, yakınlaştırma ve paneller arası geçiş sırasında seri verilerini bellekte tutabilir.

![CarbonPlot ile çizilen, aynı frekansta ve farklı hızlarda sönümlenen iki salınım](docs/oscillations.png)

İki eğri aynı yer değiştirme değerinden başlıyor. İkinci saniyeden sonra turuncu eğrinin tepe değerleri 0,2 mm’nin altında kalıyor. [Örnek kod](tools/headless_2d/examples/oscillations.rs), her biri 1.201 noktadan oluşan iki yapay sinyali üretip çiziyor.

## Bir Rust projesine ekleme

Güncel kararlı Rust sürümünü kullanın. Çekirdek kütüphane Python, Qt veya Datenburg kurulumu gerektirmez. GitHub üzerinden dağıtılan 0.3.0 sürümünü ve örnekte kullanılan JSON yardımcısını Cargo projenize ekleyin.

```sh
cargo add carbonplot-core --git https://github.com/aserdargl/CarbonPlot --tag v0.3.0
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

Her sürümde eklenenler [değişiklik günlüğünde](CHANGELOG.md) listelenir.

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

## Grafik çizme

![63 örneğin her biri için küçük bir grafik: çizgi ve kutu grafiklerinden Smith abağına ve eş yüzeylere](docs/types.png)

[Çizim motoru](tools/headless_2d) 60'tan fazla grafik türünü PNG, SVG ve PDF olarak çizer. Python, tarayıcı ve komut satırı aynı motoru kullanır. [Galeride](examples/gallery.py) yukarıdaki her grafiğin kısa bir örneği bulunur.

```python
import carbonplot as cp

fig = cp.Figure("Kareler", x_label="x", theme="dark")
fig.scatter([0, 1, 2], [0, 1, 4], name="veri").line([0, 1, 2], [0, 1, 4], dash="dashed")
fig.save("kareler.pdf")
fig.show()
```

- **[Python paketi](crates/carbonplot-plot):** `python -m pip install ./crates/carbonplot-plot` komutuyla derlenir. Tek bağımlılığı NumPy'dir.
- **[Tarayıcı](crates/carbonplot-web):** Yakınlaştırma, bağlı eksenler ve canlı veri sunan etkileşimli grafikler 1,1 MB yer tutar.
- **Rust:** Grafikler [katmanlardan](tools/headless_2d/src/layer.rs) veya [hazır türlerden](tools/headless_2d/src/types) oluşturulur.
- **Komut satırı:** `cargo run -p carbonplot-headless-2d --example chart -- font.ttf grafik.json grafik.svg`

### Hız

Tablo, bir Windows bilgisayarda grafiği ve dosyasını oluşturma süresini gösterir. Kendi bilgisayarınızda ölçmek için `python tools/compare.py` komutunu çalıştırın.

| Grafik | Çıktı | CarbonPlot | Matplotlib 3.10 |
|---|---|---:|---:|
| Çizgi, 1,000 | PNG | 7 ms | 30 ms |
| Çizgi, 1,000,000 | PNG | 36 ms | 218 ms |
| Çizgi, 100,000 | SVG | 4 ms | 29 ms |
| Nokta, 1,000 | PNG | 7 ms | 29 ms |
| Nokta, 100,000 | PNG | 15 ms | 123 ms |
| Nokta, 1,000,000 | PNG | 40 ms | 951 ms |
| Nokta, 10,000 | PDF | 10 ms | 93 ms |
| Isı haritası, 1,000,000 | PNG | 46 ms | 92 ms |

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

CarbonPlot [MIT lisansıyla](LICENSE) yayımlanır. Deneysel çizim aracının yazı karakterlerini işleyen algoritması FreeType ekibinin çalışmalarından yararlanır. Ayrıntılar [çizim aracı belgesinde](tools/headless_2d/README.md) bulunur. Yerleşik yazı tipi DejaVu Sans'ın bir bölümüdür ve [kendi lisansıyla](tools/headless_2d/assets/LICENSE_DEJAVU) dağıtılır.
