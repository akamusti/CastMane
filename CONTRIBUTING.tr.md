# CastMane'e katkıda bulunma

Issue ve pull request'lere açığız. Kayıp ya da bozuk görüntüyle ilgili hata
bildirimlerine lütfen kayıtla ilgili test kanıtını ekleyin (`ffprobe`
çıktısı, tekrarlama adımları) — crash-güvenliği bu uygulamanın varlık nedeni.

## Geliştirme ortamı

Teslim edilen arayüz Rust/GTK4 ikilisidir:

```bash
sudo dnf install gtk4-devel   # Fedora; diğer dağıtımlar: GTK4 dev paketi
cargo build --release --manifest-path rust/Cargo.toml -p castmane-ui
./rust/target/release/castmane-ui
```

Eski Python (Qt) arayüzü de kaynaktan çalışmaya devam eder:

```bash
python3 -m venv .venv && source .venv/bin/activate
pip install -e ".[dev]"
python3 -m castmane
```

Python tarafının kullandığı PyO3 köprüsünü (`castmane._core`) derlemek için
bkz. [rust/README.md](rust/README.md).

## Testler

```bash
python3 -m pytest -q            # Python testleri (GUI testleri için QT_QPA_PLATFORM=offscreen)
python3 -m ruff check src tests # lint
cargo test --manifest-path rust/Cargo.toml -p castmane-core
```

Notlar:

- Wayland portalı uçtan uca çalıştırmak için gerçek donanım gerekir;
  headless ortamlarda gerçek portal beklemek yerine subprocess'leri mock'layın.
- Kayıt değişiklikleri PR açıklamasına `ffprobe` kanıtı içermelidir.
- Arayüz değişiklikleri etkilenen sayfanın ekran görüntüsünü içermelidir.

## Değişiklik yapma

- **Bir issue, bir dal, bir PR.** `main`'den `feat/<kısa-konu>` ya da
  `fix/<kısa-konu>` dalı açın; düzeltmeler doğrudan `main`'e değil PR ile girer.
- Commit ve PR mesajları İngilizce, conventional biçimde olur (`feat:`,
  `fix:`, `docs:`, `test:`, `refactor:`).
- PR açıklaması: neyin bozuk olduğu, nasıl tekrar üretileceği, beklenen ve
  gerçekleşen davranış — ve son satırda `Closes #<n>`.
- Push öncesi `pytest -q` ve `ruff check` temiz olmalıdır.
- `README.md`'yi değiştirirseniz aynı PR'da `README.tr.md`'yi de güncelleyin.
- Kayıt ya da derleme çıktısı asla commit'lenmez: `*.part`, `*.AppImage`,
  `AppDir/`, `build/`, `dist/`, `Videos/`, `.venv*/`, `__pycache__/`, `.env`.
- Sürüm artışı, gerektiği PR'da yapılır (`pyproject.toml` ve
  `src/castmane/__init__.py` senkron); minor/major artış önce onay ister.

## Bilinmesi gereken crash-güvenliği kuralları

Bu kurallar yük taşıyor — lütfen bütünlüklerini koruyun:

- Kayıtlar `.part` dosyasına yazılır ve yalnızca temiz bir duruşta atomik
  yeniden adlandırma ile final adına taşınır. Boş/sıfır baytlık `.part`
  asla promote edilmez; crash artıkları sorulmadan asla otomatik silinmez.
- Kapanış sırası `SIGINT → SIGTERM → SIGKILL`'dir; pause `SIGSTOP`,
  resume `SIGCONT`'dur ve duraklatılmış kayıt dururken önce resume edilir.
- Hiçbir yerde `shell=True` yok: subprocess argümanları her zaman listedir.
- Portal D-Bus imzaları çalışma anında keşfedilir — asla hardcode edilmez.
- `AppConfig.save()/load()/from_dict()` asla exception fırlatmaz: bozuk ya
  da eski ayar dosyası demek, varsayılanlar demektir.

Daha derin arka plan için bkz. [AGENTS.md](AGENTS.md) ve
[göç yol haritası](docs/RUST_MIGRATION_ROADMAP.md).
