# SellerPilot - Geliştirme Rehberi

**Durum:** Taslak v1 · **Son güncelleme:** 2026-12-07

> Bu rehber iskelet kurulmadan önce yazıldı; komutlar hedeflenen yapıyı tanımlar.
> Bağlayıcı kurallar için `AGENTS.md`, tasarım kararları için `docs/ARCHITECTURE.md`.

## 1. Ön Koşullar

| Araç | Sürüm | Not |
|---|---|---|
| Rust | stable (rustup) | edition 2024 |
| Docker | güncel | Postgres + yerel geliştirme |
| sqlx-cli | güncel | `cargo install sqlx-cli --no-default-features --features postgres` |
| Node.js | 24 LTS | panel (Next.js) |
| Git | güncel | conventional commit |

Windows'ta tüm komutlar **PowerShell** içindir.

## 2. Depo Yapısı (planlanan)

```text
sellerpilot/
  Cargo.toml              # workspace + [workspace.lints]
  crates/
    domain/               # Kanonik model, Newtype'lar, DomainError
    connectors/           # Trendyol / Hepsiburada / Amazon / Etsy adaptörleri
    rules/                # Deterministik kural motoru
    ai/                   # AI orkestrasyon + maliyet defteri
    executor/             # Geri yazma, rate-limit, audit
    api/                  # Axum (REST + SSE/WS)
  migrations/             # sqlx migrasyonları (forward-only)
  docs/
    ARCHITECTURE.md
  tests/                  # entegrasyon, replay korpusu
  fixtures/               # kayıtlı pazaryeri JSON yanıtları
  AGENTS.md
  DEVELOPMENT.md
```

## 3. İlk Kurulum

```powershell
cd sellerpilot
copy .env.example .env

# Postgres
docker compose up -d postgres

# Veritabanı ve şema
cargo sqlx database create
cargo sqlx migrate run

# Derleme + test
cargo build --workspace
cargo test --workspace
```

## 4. Konfigürasyon

- Tüm ayarlar ortam değişkenleriyle, `SELLERPILOT_` önekiyle gelir.
- `.env.example` her anahtarın örneğini ve açıklamasını içerir; `.env` asla commit edilmez.
- Sırlar (pazaryeri API anahtarları, DB şifresi) üretimde KMS/Vault'tan okunur.
- Zamanlar içeride **UTC**, para birimi kanonik tek bir para birimi olarak tutulur.

## 5. Veritabanı ve Migrasyon

- Migrasyonlar `sqlx migrate add <ad>` ile üretilir; **forward-only**.
- Parasal alanlar: `NUMERIC(18, 4)`. Oranlar: `NUMERIC(9, 6)`.
- Her tabloda `tenant_id` dış anahtar kolonu ve gerekiyorsa bileşik index (`(tenant_id, external_id)`).
- Sorgular derleme zamanında kontrol edilir:

```powershell
cargo sqlx prepare --workspace   # şema değişince .sqlx/ güncelle
cargo sqlx prepare --workspace --check   # CI'da doğrulama
```

- Canlı şemayla uyuşmayan sorgu **derleme aşamasında** reddedilir. `SQLX_OFFLINE=true` CI'da zorunludur.

## 6. Kod Standartları

### 6.1 Hata Yönetimi
- Hata tipleri `thiserror` ile tanımlanır; dışarıya tek çıkış noktası `DomainError`.
- Dış servis hataları sınırda (connector) `DomainError`'a eşlenir; `reqwest::Error` API'ye sızmaz.
- `Result<T, DomainError>` dışında dönüş tipi kullanılmaz.

### 6.2 Para
- `rust_decimal::Decimal` veya kuruş bazlı `i64`; asla `f64`/`f32`.
- Yuvarlama açıkça `RoundingStrategy` ile yapılır; her pazaryerinin yuvarlama kuralı test edilir.

### 6.3 Loglama
- `tracing` + yapılandırılmış alanlar (`tenant_id`, `listing_id`, `job_id`).
- PII loglanmaz; token ve anahtar maskelenir.

### 6.4 Async
- Bloklayan işler `spawn_blocking`; kilit `.await` boyunca tutulmaz (bkz. `AGENTS.md` madde 3-4).
- Kanal kapasitesi daima sabittir; retry sınırlıdır.

## 7. Test Stratejisi

| Katman | Araç | Ne doğrular |
|---|---|---|
| Unit | `cargo test` | Saf domain fonksiyonları, guardrail kuralları |
| Property | `proptest` | Para invariants (toplam = parçalar), "guardrail asla maliyet altı fiyat üretmez" |
| Contract | `wiremock` + kayıtlı fixture'lar | Connector ↔ kanonik model eşlemesi |
| Replay | `fixtures/raw/` korpusu | Normalizer sürüm değişiminde geriye dönük uyum |
| Integration | `sqlx::test` + testcontainers | Repo sorguları, **tenant izolasyonu** (A tenant'ı B'nin verisini göremez) |
| E2E smoke | docker compose | API ↔ DB ↔ sahte pazaryeri |

Her yeni pazaryeri davranışı için önce gerçek yanıttan fixture kaydedilir, test onunla yazılır.

## 8. CI Kapıları (birleşme için zorunlu)

GitHub Actions üzerinde sırasıyla:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo sqlx prepare --workspace --check` (`SQLX_OFFLINE=true` ile derleme)
4. `cargo test --workspace`
5. `cargo deny check` (lisans + güvenlik açığı taraması)
6. Panel hazır olduğunda: `npm run lint`, `npm run build --prefix frontend`

Hepsi yeşil olmadan ana dala birleşme yok; branch protection bunu zorunlu kılar.

## 9. Commit, Dal ve PR

- Conventional Commits: `feat(connectors): trendyol order sync`
- Dal adı: `feat/`, `fix/`, `refactor/`, `docs/`
- PR şablonu zorunlu alanlar: ne değişti, neden, nasıl test edildi, risk, ekran görüntüsü (UI ise).
- En az bir gözden geçirme; kural ihlali varsa reddedilir.

### İnceleme kontrol listesi
- [ ] `unwrap`/`expect`/`panic` yok
- [ ] Para hesabında `f64` yok, `NUMERIC`/`Decimal` doğru
- [ ] Her yeni sorgu `tenant_id` içeriyor
- [ ] Onaysız yazma yolu yok (typestate)
- [ ] Kanal sabit kapasiteli, retry sınırlı, timeout var
- [ ] Fixture/test eklendi
- [ ] Docs güncellendi

## 10. Gözlemlenebilirlik

Yayına çıkmadan önce toplanacak metrikler:
- Kuyruk gecikmesi ve doluluk oranı (backpressure göstergesi)
- Echo-suppression isabet oranı
- Guardrail red oranı
- Pazaryeri başına gecikme / hata oranı
- Tenant başına AI maliyeti (maliyet defterinden)

`tracing` ile yapılandırılmış log + `metrics` crate ile Prometheus çıktısı; ileride OpenTelemetry.

## 11. Sürüm ve Yayın

- Docker imajı GHCR'a `main` üzerinde yayınlanır (SpectraX'teki iş akışına benzer).
- Ortamlar: `dev`, `prod`. Migrasyonlar yayın öncesi init job olarak çalışır.
- Sürüm notları `CHANGELOG.md`'de tutulur.

## 12. Tamamlanma Tanımı (DoD)

Bir iş şu şartlarla biter:
- [ ] `clippy -D warnings` temiz, testler yeşil
- [ ] `.sqlx` metadata güncel
- [ ] Yeni davranış için test (unit + fixture)
- [ ] `AGENTS.md` kurallarına uygun
- [ ] Docs güncel
- [ ] PR gözden geçirildi ve birleşti
