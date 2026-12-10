# SellerPilot

Pazaryeri satıcıları için AI fiyat asistanı: **AI fiyat önerir, satıcı onaylar, worker pazaryerine uygular.**

Trendyol gibi pazaryerlerinde satış yapan satıcılar ve operasyon ekipleri içindir. Satıcı panelden önerileri tek tek onaylar veya reddeder; onaysız hiçbir değişiklik pazaryerine yazılmaz.

> **Durum:** çalışan çekirdek dilim (testli). Hazır: çok kiracılı worker, `Authorization: Bearer` kimlik doğrulama, OpenAI uyumlu LLM entegrasyonu (Mercury 3) ve öneri onay/red akışı. Ürün henüz tamamlanmadı.
> Tasarım kararları: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) ·
> Geliştirme kuralları: [`AGENTS.md`](AGENTS.md) · Kurulum: [`DEVELOPMENT.md`](DEVELOPMENT.md)

## Ne yapar?

1. **Senkron** – Trendyol'dan sipariş ve ürün sayfalarını çeker, kanonik modele çevirir, veritabanına yazar.
2. **Önerir** – deterministik kurallar (ör. marj koruma) ve OpenAI uyumlu LLM (ör. Mercury 3) taslak fiyat önerileri üretir. Her AI çağrısı tenant bazlı maliyet defterine yazılır ve bütçe kapısından geçer.
3. **Onaylar** – öneri yalnızca insan onayından sonra yürütme kuyruğuna (outbox) girer; guardrail fiyatı kontrol eder. Reddedilen öneri kuyruğa hiç girmez.
4. **Yürütür** – çok kiracılı worker outbox'ı tüketir, sınırlı kanal + retry + devre kesiciyle pazaryerine yazar; yankı döngüsü echo-suppression ile engellenir.

## Panelden neler yapılır?

Panel (`frontend/`) tek sayfalık bir operasyon ekranıdır; erişim anahtarını girince mağazanın (tenant) verileri yüklenir.

- **Erişim anahtarıyla giriş:** API anahtarını girerek bağlanırsın; anahtar tarayıcıda yerel olarak saklanır.
- **Önerileri onaylama/reddetme:** onay bekleyen fiyat önerilerini tek tek onaylar veya reddedersin; onaylanan öneri outbox'a yazılır.
- **Ürün maliyeti girme:** ilan listesinden bir ürünün birim maliyetini girersin/güncellersin; marj koruma ve guardrail bu değeri kullanır.
- **Pazaryeri bağlantısı:** Trendyol satıcı ID'si, API key ve secret'ı kaydedersin; sırlar arayüzde bir daha gösterilmez.
- **API anahtarı yönetimi:** yeni anahtar üretir, mevcut anahtarları listeler ve iptal edersin; düz metin anahtar yalnızca bir kez gösterilir.
- **İzleme:** AI kullanımı, son siparişler, karar verilmiş öneriler ve ölü mektuplar (DLQ) aynı ekranda görünür.

## Geliştiriciler için

> Aşağıdaki bölümler kurulum ve geliştirme içindir; ürünü kullanmak için gerekli değildir.

### Çalışma alanı (Rust workspace)

| Crate | Sorumluluk |
|---|---|
| `sellerpilot-domain` | Kanonik model: para (`Decimal`), kimlikler, typestate onay |
| `sellerpilot-rules` | Guardrail, echo-suppression, fiyatlandırma üreteçleri |
| `sellerpilot-connectors` | Trendyol DTO'ları, HTTP istemcisi, normalizasyon |
| `sellerpilot-executor` | Sınırlı kanal, retry/backoff, DLQ, devre kesici |
| `sellerpilot-store` | Postgres (SQLx): sipariş, ilan, öneri, outbox, API anahtarı, pazaryeri kimlik bilgisi, AI maliyet defteri |
| `sellerpilot-worker` | Çok kiracılı dispatcher, Trendyol istemcisi, senkron ve çalışan ikili |
| `sellerpilot-api` | Axum HTTP API (bearer kimlik doğrulama); operasyon ikilileri `sellerpilot-migrate` ve `sellerpilot-keygen` |
| `sellerpilot-ai` | LLM soyutlaması, OpenAI uyumlu istemci, istem üretimi, mikro-USD maliyet/bütçe |

Panel: `frontend/` (Next.js 15 + React 19 + TypeScript).

### Hızlı başlangıç

Gerekenler: Rust (stable), Docker, Node.js 24.

```powershell
# 1) Veritabanı
docker compose up -d postgres
copy .env.example .env

# 2) API
$env:DATABASE_URL = 'postgres://sellerpilot:sellerpilot@localhost:5432/sellerpilot'
sqlx migrate run
$env:TENANT_NAME = 'demo'; cargo run -p sellerpilot-api --bin keygen   # anahtar yalnızca bir kez gösterilir
cargo run -p sellerpilot-api        # http://127.0.0.1:8080

# 3) Panel (ayrı terminal)
npm install --prefix frontend
npm run dev --prefix frontend       # http://localhost:3000
```

API istekleri `Authorization: Bearer <api-key>` başlığıyla kimlik doğrulanır; anahtarın yalnızca SHA-256 özeti veritabanında saklanır. PowerShell'de ortam değişkeni satır içi verilemez; önce `$env:TENANT_NAME = 'demo'` çalıştırın.

AI önerisi isteğe bağlıdır: `SELLERPILOT_LLM_BASE_URL`, `SELLERPILOT_LLM_API_KEY`, `SELLERPILOT_LLM_MODEL` ve token fiyatları tanımlıysa AI ucu etkinleşir (OpenAI uyumlu sağlayıcı, ör. Mercury 3); tanımlı değilse uç 503 döner.

### Docker ile

`docker-compose.yml` tam yığını içerir: `postgres`, `migrate`, `api` ve `frontend`.

```powershell
docker compose up -d --build            # API :8080, panel :3000
docker compose --profile worker up -d   # worker
```

`migrate` servisi şemayı uyguladıktan sonra `api` başlar. Worker profili tenant'ları ve pazaryeri kimlik bilgilerini veritabanından okur (çoğu durumda yalnızca `TRENDYOL_BASE_URL` gerekir); `TENANT_ID` ortam değişkeni gerekmez.

### Testler

```powershell
$env:DATABASE_URL = 'postgres://sellerpilot:sellerpilot@localhost:5432/sellerpilot'
cargo fmt --all -- --check
cargo test --workspace             # birim + entegrasyon (gerçek Postgres)
cargo clippy --workspace --all-targets -- -D warnings
cargo sqlx prepare --workspace --check
npm run build --prefix frontend
```

### İlkeler

- Parasal hesap her yerde `rust_decimal::Decimal` + Postgres `NUMERIC`; `f64` yasak.
- Panik yasak: üretim kodunda `unwrap`/`expect`/`panic!` yok, hatalar `DomainError` üzerinden akar.
- Tenant izolasyonu Newtype kimlikler ve her sorguda `tenant_id` filtresiyle garanti edilir.
- Onaysız pazaryeri yazımı tip düzeyinde imkânsızdır (`DraftProposal` → `ApprovedProposal`).
- Sınırlı kanallar ve sınırlı retry: backpressure, DLQ.

Ayrıntılı kurallar için [`AGENTS.md`](AGENTS.md).
