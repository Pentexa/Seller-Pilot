# AGENTS.md - SellerPilot Bağlayıcı Geliştirme Kuralları

> Bu dosya, bu depoda çalışan **tüm ajanlar ve geliştiriciler** için bağlayıcıdır.
> İstek ile kural çelişirse **kural kazanır**. İstisna yalnızca PR açıklamasında
> gerekçelendirilmiş ve gözden geçirilmiş şekilde verilebilir.

## Kapsam

- Bu kurallar **metargon** deposunun tamamına uygulanır.
- Kural ihlali içeren hiçbir PR ana dala birleştirilemez.

---

## 1. Panik Yasak (`.unwrap()`, `.expect()`, `panic!()` Yok)

Tek bir bozuk pazaryeri JSON payload'ı tüm Tokio worker sürecini çökertemez.

**Uygulama:**
- `clippy::unwrap_used`, `clippy::expect_used` ve `clippy::panic` **deny** seviyesinde.
- Her hata `thiserror` ile tanımlı `DomainError` üzerinden `Result<T, DomainError>` olarak yukarı taşınır.
- Dizi erişimlerinde `slice[i]` yerine **her zaman** `.get(i)` kullanılır (`clippy::indexing_slicing = "deny"`).
- Test kodunda `unwrap()` serbesttir; üretim kodunda asla.

**Yasak:**
```rust
let value = map.get("key").unwrap();
let first = items[0];
panic!("impossible");
```

**Zorunlu:**
```rust
let value = map.get("key").ok_or(DomainError::MissingField("key"))?;
let first = items.first().ok_or(DomainError::EmptyCollection)?;
return Err(DomainError::InvariantViolated("impossible state"));
```

**Workspace lint ayarı (Cargo.toml):**
```toml
[workspace.lints.clippy]
unwrap_used     = "deny"
expect_used     = "deny"
panic           = "deny"
indexing_slicing = "deny"
```

Her crate kendi `Cargo.toml`'unda bunu miras alır:
```toml
[lints]
workspace = true
```

---

## 2. Para ve Marj Hesaplarında `f64` / `f32` Yasak

Hak ediş (Settlement), komisyon, ceza (Penalty) ve kâr marjı hesaplarında kayan nokta yuvarlama sapması kabul edilemez.

**Uygulama:**
- Postgres'te tüm parasal alanlar `NUMERIC(18, 4)` (veya gerekiyorsa `NUMERIC(20, 6)`).
- Rust tarafında `rust_decimal::Decimal` (sqlx'in `rust_decimal` özelliği ile) veya kuruş bazlı `i64`.
- Aynı toplamda iki temsil **karıştırılmaz** (bir hesap ya tamamen `Decimal` ya tamamen kuruş).
- Oranlar (komisyon %, marj %) da `Decimal` olarak tutulur; `Decimal::from_str("0.20")`.
- `f64` yalnızca UI grafiği gibi para dışı görselleştirmede kullanılabilir.

**Yasak:**
```rust
let total: f64 = price * 1.20;
```

**Zorunlu:**
```rust
let total = price * Decimal::from_str("1.20")?; // Decimal
// veya kuruş bazında
let total_kurus: i64 = price_kurus + commission_kurus;
```

---

## 3. Async Runtime İçinde Bloklayan İşlem Yasak

Tokio worker thread'lerini kilitleyen `std::thread::sleep`, senkron I/O veya ağır CPU-bound işler (büyük XML/CSV rapor ayrıştırma gibi) event loop'u dondurur ve webhook zaman aşımlarına yol açar.

**Uygulama:**
- CPU ağırlıklı işler `tokio::task::spawn_blocking` havuzuna izole edilir.
- Dosya işlemleri `tokio::fs`, bekleme `tokio::time::sleep`.

**Yasak:**
```rust
std::thread::sleep(dur);
std::fs::read(path)?;
let parsed = heavy_xml_parse(bytes); // worker içinde
```

**Zorunlu:**
```rust
tokio::time::sleep(dur).await;
tokio::fs::read(path).await?;
let parsed = tokio::task::spawn_blocking(move || heavy_xml_parse(bytes)).await??;
```

---

## 4. `.await` Boyunca `std::sync::Mutex` Tutmak Yasak

Kilit elindeyken `.await` çağırmak deadlock ve `Send` hataları üretir.

**Uygulama:**
- Kısa süreli bellek içi durumlar (echo-suppression hash haritası gibi) için `DashMap`.
- Kilit gerekiyorsa, `.await` öncesinde scope dışına çıkarıp bırak.
- `.await` boyunca kilit şartsa **yalnızca** `tokio::sync::Mutex`.

**Yasak:**
```rust
let guard = std_mutex.lock().map_err(|_| DomainError::LockPoisoned)?;
http_call().await; // kilit hâlâ elimde
```

**Zorunlu:**
```rust
{
    let guard = std_mutex.lock().map_err(|_| DomainError::LockPoisoned)?;
    update_state(&guard);
} // kilit burada bırakıldı
http_call().await;
```

---

## 5. Tip Güvenli Tenant İzolasyonu (Newtype Zorunluluğu)

Ham `Uuid` veya `i64` parametreleri yanlışlıkla yer değiştirebilir; bu, bir müşterinin verisinin başka müşteriye işlem görmesi demektir.

**Uygulama:**
- `struct TenantId(Uuid);` `struct ListingId(Uuid);` `struct OrderId(Uuid);` gibi Newtype sarmalayıcılar.
- Veri erişim katmanındaki hiçbir fonksiyon `&TenantId` almadan `SELECT`, `UPDATE` veya `DELETE` çalıştıramaz.
- Her sorguda `WHERE tenant_id = $1` zorunludur; tenant filtresi olmayan sorgu code review'da reddedilir.

**Zorunlu desen:**
```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TenantId(Uuid);

pub trait ListingRepo {
    async fn find(
        &self,
        tenant: &TenantId,
        id: ListingId,
    ) -> Result<Option<Listing>, DomainError>;
}
```

---

## 6. Geçersiz Durumlar Derleme Zamanında İmkânsız Olmalı

Onay kuyruğundaki bir AI önerisi onaylanmadan Eylem Yürütücü'ye geçememelidir. Çalışma zamanı `if` kontrolleri yerine **Typestate** deseni kullanılır: onaysız nesneyi pazaryerine basan kod **hiç derlenmez**.

**Zorunlu desen:**
```rust
pub struct DraftProposal { /* id, action, ... */ }
pub struct ApprovedProposal { /* id, action, approved_by, approved_at */ }

impl DraftProposal {
    pub fn approve(self, by: UserId) -> ApprovedProposal { /* ... */ }
}

// Yürütücü yalnızca onaylıyı kabul eder:
pub async fn execute(proposal: ApprovedProposal, /* ... */) -> Result<(), DomainError> { /* ... */ }
```

---

## 7. Sınırsız Kanal (`unbounded_channel`) ve Sınırsız Retry Yasak

Pazaryeri API'si yavaşladığında sınırsız kuyruklar RAM'i tüketip süreci OOM ile öldürür.

**Uygulama:**
- Daima kapasitesi sabit `tokio::sync::mpsc::channel(N)` ile **backpressure** uygula.
- Her dış `reqwest` istemcisinde **sert timeout** ve **jitter içeren üstel geri çekilme** (exponential backoff).
- Retry sayısı sınırlıdır (örn. maks. 5 deneme); tükenince mesaj DLQ'ya (dead letter queue) düşer.
- Eşzamanlılık `tokio::sync::Semaphore` ile sınırlanır.

**Yasak:**
```rust
let (tx, rx) = mpsc::unbounded_channel();
loop { retry_forever().await; }
```

**Zorunlu:**
```rust
let (tx, rx) = tokio::sync::mpsc::channel(1024);
let client = reqwest::Client::builder()
    .timeout(Duration::from_secs(10))
    .build()?;
let backoff = ExponentialBackoffBuilder::new()
    .with_max_elapsed_time(Some(Duration::from_secs(60)))
    .build(); // jitter dahil
```

---

## 8. SQL ve Linter Doğrulaması CI Kapısı Olmalı

`cargo clippy -- -D warnings` ve sqlx derleme zamanı şema doğrulaması (`cargo sqlx prepare --check`) geçmeden hiçbir commit ana dala giremez; canlı veritabanı şemasıyla uyuşmayan sorgu derleme aşamasında reddedilir.

**Uygulama:**
- Sorgular `sqlx::query!` / `query_as!` makrolarıyla derleme zamanında kontrol edilir.
- `.sqlx/` dizini (offline metadata) commit edilir; şema değişince `cargo sqlx prepare --workspace` ile güncellenir.
- CI'da `SQLX_OFFLINE=true` ile derleme yapılır.

**Zorunlu CI adımları:**
```yaml
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo sqlx prepare --workspace --check
- cargo test --workspace
- npm run lint --prefix frontend   # panel hazır olduğunda
```

---

## 9. Ek Operasyonel Kurallar

- **Sırlar:** API anahtarları, token'lar ve `.env` asla commit edilmez; KMS/Vault'ta şifreli tutulur.
- **PII ve KVKK:** Müşteri adı/telefonu içeren mesaj verileri loglanmaz; ham veri saklama süresi tanımlıdır.
- **Migrasyonlar:** Yalnızca ileri yönlüdür (forward-only); çalışan migrasyon değiştirilmez, yenisi eklenir.
- **Denetim:** Pazaryerine yapılan her geri yazma audit log'a düşer (kim, neyi, ne zaman, hangi değerle).
- **Doküman-kod senkronu:** Mimariyi etkileyen değişiklik aynı PR'da `docs/ARCHITECTURE.md`'yi günceller.
- **Kapsam:** Yeni dış bağımlılık (crate) eklemeden önce bakım durumu ve lisans kontrol edilir.

## İhlal Halinde

CI kapıları kırmızıdır ve PR birleştirilmez. "Sonra düzeltirim" diye bir istisna yoktur; kural bu deponun güvenlik ağıdır.
