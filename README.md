# CarbonPlot
CarbonPlot, Datenburg'dan bağımsız bir Rust grafik çekirdeği projesidir.
Aşama 1 yalnızca workspace iskeleti, dondurulmuş fixture ve API sözleşmesini kurar.
`crates/carbonplot-core` boş ve unsafe kodu yasaklayan kütüphanedir.
`crates/carbonplot-py` workspace dışında tutulan manifest yer tutucusudur.
Bu aşamada CarbonPlot Rust uygulama kaynakları taşınmaz ve renderer geliştirilmez.
Qt codec, Python/NumPy, harita, pencere ve depolama işleri core sınırının dışındadır.
`fixtures/INVENTORY.md` mevcut verilerin kaynağını, hash'ini ve aktarım adaylarını kaydeder.
`docs/API_CONTRACT.md` mevcut yüzeyi dondurur; `docs/DECISIONS.md` ayrıştırma kararlarını açıklar.
Sonraki aşamalarda Datenburg, eski dokuz capability ve JSON şemalarını koruyan bir facade ile core'a bağlanacaktır.
