# SellerPilot

Pazaryeri satıcıları için AI operasyon asistanı: fiyat önerisi, insan onayı ve Trendyol senkronu.

> **Durum:** erken çekirdek dilim (çalışıyor, testli; ürün henüz tamamlanmadı).
> Tasarım kararları: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) ·
> Geliştirme kuralları: [`AGENTS.md`](AGENTS.md) · Kurulum: [`DEVELOPMENT.md`](DEVELOPMENT.md)

## Ne yapar?

1. **Senkron** – Trendyol'dan sipariş ve ürün sayfalarını çeker, kanonik modele çevirir, veritabanına yazar.
2. **Önerir** – deterministik kurallar (ör. marj koruma) taslak fiyat önerileri üretir; LLM katmanı sağlayıcıdan bağımsız olarak hazırdır.
3. **Onaylar** – öneri yalnızca insan onayından sonra yürütme kuyruğuna (outbox) girer; guardrail fiyatı kontrol eder.
4. **Yürütür** – worker outbox'ı tüketir, sınırlı kanal + retry + devre kesiciyle pazaryerine yazar; yankı döngüsü echo-suppression ile engellenir.

## Çalışma alanı (Rust workspace)

| Crate | Sorumluluk |
|---|---|
| `sellerpilot-domain` | Kanonik model: para (`Decimal`), kimlikler, typestate onay |
| `sellerpilot-rules` | Guardrail, echo-suppression, fiyatlandırma üreteçleri |
| `sellerpilot-connectors` | Trendyol DTO'ları, HTTP istemcisi, normalizasyon |
| `sellerpilot-executor` | Sınırlı kanal, retry/backoff, DLQ, devre kesici |
| `sellerpilot-store` | Postgres (SQLx): sipariş, ilan, öneri, outbox, AI maliyet defteri |
| `sellerpilot-worker` | Dispatcher, Trendyol istemcisi, senkron ve çalışan ikili |
| `sellerpilot-api` | Axum HTTP API; operasyon ikilileri `sellerpilot-migrate` ve `sellerpilot-keygen` |
| `sellerpilot-ai` | LLM soyutlaması, istem üretimi, mikro-USD maliyet/bütçe |

Panel: `frontend/` (Next.js 15 + React 19 + TypeScript).

## Hızlı başlangıç

Gerekenler: Rust (stable), Docker, Node.js 24.

```powershell
# 1) Veritabanı
docker compose up -d postgres
copy .env.example .env

# 2) API
$env:DATABASE_URL = 'postgres://sellerpilot:sellerpilot@localhost:5432/sellerpilot'
sqlx migrate run
$env:TENANT_NAME = 'demo'; cargo run -p sellerpilot-api --bin sellerpilot-keygen   # anahtar yalnızca bir kez gösterilir
cargo run -p sellerpilot-api        # http://127.0.0.1:8080

# 3) Panel (ayrı terminal)
npm install --prefix frontend
npm run dev --prefix frontend       # http://localhost:3000
```

API istekleri `Authorization: Bearer <api-key>` başlığıyla kimlik doğrulanır; anahtarın yalnızca SHA-256 özeti veritabanında saklanır. PowerShell'de ortam değişkeni satır içi verilemez; önce `$env:TENANT_NAME = 'demo'` çalıştırın.

## Docker ile

`docker-compose.yml` tam yığını içerir: `postgres`, `migrate`, `api` ve `frontend`.

```powershell
docker compose up -d --build            # API :8080, panel :3000
docker compose --profile worker up -d   # worker (TENANT_ID + Trendyol kimlik bilgileri gerekir)
```

`migrate` servisi şemayı uyguladıktan sonra `api` başlar. `worker` profili tenant'ları ve pazaryeri kimlik bilgilerini veritabanından okur (çoğu durumda yalnızca `TRENDYOL_BASE_URL` gerekir).

## Testler

```powershell
$env:DATABASE_URL = 'postgres://sellerpilot:sellerpilot@localhost:5432/sellerpilot'
cargo fmt --all -- --check
cargo test --workspace             # birim + entegrasyon (gerçek Postgres)
cargo clippy --workspace --all-targets -- -D warnings
cargo sqlx prepare --workspace --check
npm run build --prefix frontend
```

## İlkeler

- Parasal hesap her yerde `rust_decimal::Decimal` + Postgres `NUMERIC`; `f64` yasak.
- Panik yasak: üretim kodunda `unwrap`/`expect`/`panic!` yok, hatalar `DomainError` üzerinden akar.
- Tenant izolasyonu Newtype kimlikler ve her sorguda `tenant_id` filtresiyle garanti edilir.
- Onaysız pazaryeri yazımı tip düzeyinde imkânsızdır (`DraftProposal` → `ApprovedProposal`).
- Sınırlı kanallar ve sınırlı retry: backpressure, DLQ.

Ayrıntılı kurallar için [`AGENTS.md`](AGENTS.md).
