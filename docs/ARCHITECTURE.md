# SellerPilot - Mimari

**Durum:** Taslak v1 · **Son güncelleme:** 2026-12-07

> Bu doküman karar verir; kod ona uyar. Mimariyi etkileyen her değişiklik önce bu
> dosyayı günceller. Bağlayıcı kod kuralları: `../AGENTS.md`.

## 1. Ürün Özeti

Pazaryeri satıcılarının (Trendyol, Hepsiburada, Amazon, Etsy) operasyonunu yöneten
AI asistanı: fiyat/marj/stok otomasyonu, ilan optimizasyonu, reklam, iade ve ceza
itirazları. Gelir modeli: abonelik + kullanım kredisi.

## 2. Tasarım İlkeleri

1. **Çekirdek deterministik, AI kenarda.** Fiyat, stok ve marj hesapları düz algoritmadır.
   LLM yalnızca olay bazlı, kotalı ve önbellekli işlerde devreye girer.
2. **Tek kanonik model.** Pazaryeri = connector. Yeni pazaryeri eklemek AI katmanını değiştirmez.
3. **Onaysız geri yazma yok.** Riskli eylemler typestate ile onay kuyruğundan geçer;
   her yazma audit log'a düşer.
4. **Maliyet mimarinin parçasıdır.** Her AI çağrısı tenant bazlı maliyet defterine yazılır;
   global kill-switch vardır.
5. **Arıza varsayılandır.** Timeout, sınırlı retry, circuit breaker, DLQ.

## 3. Sistem Şeması

```text
[Trendyol] [Hepsiburada] [Amazon SP-API] [Etsy]
     │            │              │            │
     └──────── Connector katmanı (Rust / Tokio) ─────────┘
       auth (single-flight token refresh) · inbound rate-limit
       polling/webhook · echo-suppression filtresi
                    │
       Ham veri (değişmez, object storage - S3/R2)
       connector_version + fetched_at ile mühürlü
                    │
     Normalize edici (Serde + rust_decimal)
       idempotency anahtarı + timestamp/versiyon kontrolü
       → Kanonik model: Product / Listing / Order / Return /
         Settlement / Penalty / AdSpend / Message
                    │
     Ingestion kuyruğu (bounded mpsc - backpressure)
                    │
                    ▼
     Postgres (SQLx - önce kalıcı yazma)
       tenant · olaylar · maliyet defteri · outbox · audit
                    │
     İç Domain Event (OrderPersisted, ListingUpdated)
             ┌──────┴──────────────────┐
             ▼                         ▼
       Kural motoru (Rust)        Analitik
       (deterministik:            (marj, hız,
        fiyat, stok, marj,         iade oranı)
        uyarı)                         │
             ▲                         ▼
             │            AI orkestrasyon katmanı
             │            (öncelik kuyruğu, önbellek,
             │             kota, model yönlendirici,
             │             tenant bütçe sayacı, kill-switch)
             │                         │
             └── Guardrail ◄── Öneri (fiyat, başlık, itiraz)
                 (marj tabanı/tavanı, delta cap,
                  saat kilidi, MAP kuralları)
             │
     ┌───────┴───────┐
     ▼               ▼
Fast-Track       Onay kuyruğu
(kritik stok,    DraftProposal → ApprovedProposal (typestate)
 sert limitli)        │
     │               │
     └───────┬───────┘
             ▼
     Eylem yürütücü (Tokio workers + Governor)
       outbound rate-limit · batch birleştirici ·
       echo-hash kilidi · circuit breaker ·
       timeout + jitter'lı backoff · audit log
             │
     Rust API (Axum: REST + SSE/WS) → Next.js panel
```

## 4. Bileşen Sorumlulukları

### 4.1 Connector katmanı
Pazaryeri başına bir adaptör: kimlik doğrulama (single-flight token refresh),
gelen hız sınırı, polling/webhook alma, ham yanıtı olduğu gibi arşive yazma.
Pazaryeri özellikleri farklıdır: Amazon SP-API SigV4 imzalama + LWA token,
Etsy OAuth2, Trendyol/Hepsiburada kendi anahtar şemaları.

### 4.2 Ham veri arşivi
Değişmez (immutable) payload'lar, `connector_version` ve `fetched_at` ile mühürlü.
Amaç: yeni normalizer sürümünü **eski ham veriler üzerinde replay** edebilmek.
Pazaryerleri alanları sessizce değiştirdiği için bu arşiv en değerli hata ayıklama aracıdır.

### 4.3 Normalize edici
Ham JSON → kanonik model. Idempotency anahtarı `(marketplace, entity, external_id, version)`
ile üretilir; eski/tekrar mesajlar versiyon karşılaştırmasıyla atılır.
Pazaryeri bazlı yuvarlama, para birimi ve zaman dilimi burada kanonikleştirilir.

### 4.4 Ingestion kuyruğu
Kapasitesi sabit kanal; dolduğunda üretici bekler (backpressure). Varlık bazlı
sıralama (listing id ile keyleme) aynı ilanın olaylarının sırasız işlenmemesini sağlar.
Başarısız mesajlar sınırlı retry sonrası DLQ'ya düşer.

### 4.5 Postgres
Tek doğruluk kaynağı: tenant, kanonik varlıklar, olay kaydı, maliyet defteri,
outbox ve audit log. Parasal alanlar `NUMERIC`, zamanlar UTC.

### 4.6 Kural motoru
Deterministik, LLM'siz. Örnekler:
- Marj tabanı altındaki fiyatı işaretle,
- Kritik stok eşiği,
- Rakip fiyat farkı eşiği,
- Kampanya döneminde fiyat kilidi.

### 4.7 Analitik
Satış hızı, iade oranı, marj trendi; AI'ya ve panelde raporlara veri sağlar.

### 4.8 AI orkestrasyon katmanı
- İş türleri: `listing_optimize`, `appeal_draft`, `ad_copy`, `chat`.
- Öncelik kuyruğu, girdi-hash önbelleği, model yönlendirici
  (ucuz model önce, gerektiğinde büyük model), batch API kullanımı.
- Tenant aylık AI kredisi; sert kota; global kill-switch.
- Her iş `(job_id, tenant, model, tokens_in, tokens_out, usd)` olarak maliyet defterine yazılır.
- Hedef: 1.000 ürünlü satıcı için aylık AI maliyeti ≤ ~25 USD, brüt marj ≥ %85.

### 4.9 Guardrail
AI önerisi pazaryerine gitmeden önce deterministik filtreden geçer:
maliyet + minimum marj tabanı, MAP/tavan fiyatı, pencere başına maksimum
fiyat değişimi, blacklist saatler, kampanya kilidi. Reddedilen öneri loglanır.

### 4.10 Kuyruklar
- **Fast-Track:** kritik stok gibi zamana duyarlı eylemler; onaysız ama
  sert limitlerle (maks. delta, saatlik eylem tavanı, günlük bütçe).
- **Onay kuyruğu:** `DraftProposal` → kullanıcı onayı → `ApprovedProposal`.
  Typestate sayesinde onaysız nesne yürütücüye derlenemez.

### 4.11 Eylem yürütücü
Pazaryerine geri yazma: outbound rate-limit (Governor), toplu istek birleştirme,
echo-hash kilidi, circuit breaker, timeout ve jitter'lı backoff, audit log.
Yazma niyeti önce **outbox**'a yazılır; yürütücü onu tüketir (transactional outbox).

### 4.12 API ve panel
Axum: REST + SSE/WS. Next.js panel: ürün tablosu, onay kuyruğu, raporlar,
maliyet/kullanım göstergesi.

## 5. Kanonik Model

| Varlık | Anahtar | Notlar |
|---|---|---|
| Product | `(tenant, marketplace, external_id)` | SKU/barkod, başlık, kategori, görseller |
| Listing | `(product, version)` | Fiyat, stok, durum; append-only sürümler, kaynak: marketplace/user/AI |
| Order | `(tenant, marketplace, order_no)` | Kalemler, tutarlar, durum, UTC zamanlar |
| Return | `(tenant, marketplace, return_no)` | Sebep, durum, tutar |
| Settlement | `(tenant, marketplace, period)` | Hakediş, komisyon, kesintiler (`NUMERIC`) |
| Penalty | `(tenant, marketplace, penalty_id)` | Ceza tutarı, gerekçe, itiraz durumu (durum makinesi) |
| AdSpend | `(tenant, marketplace, campaign, day)` | Harcama, tıklama, dönüşüm |
| Message | `(tenant, marketplace, message_id)` | Müşteri soruları; PII redaksiyonu |

Ortak kolonlar: `id`, `tenant_id`, `marketplace`, `external_id`, `fetched_at`, `version`, `source`.

## 6. Echo Suppression ve Pending-Write

1. Kullanıcı/guardrail fiyat yazımını onaylar → outbox'a `PriceWrite { listing, new_price, canonical_hash }`.
2. Yürütücü pazaryerine yazar ve `pending_write(listing_id, hash, expires_at)` kaydı açar.
3. Polling/webhook aynı değeri getirirse hash eşleşir → **echo**: olay yutulur, pending kapanır.
4. Hash eşleşmezse: (a) pazaryeri değeri yuvarlamıştır → kanonik yuvarlamayla karşılaştır;
   (b) kullanıcı panelden değiştirmiştir → gerçek olay olarak işle.
5. TTL dolarsa reconciler devreye girer ve yerel durumu pazaryeriyle uzlaştırır.

Not: hash **kanonik değerler** üzerinden hesaplanır; pazaryeri `99.999` gönderirken
sen `100.00` yazmış olabilirsin.

## 7. Güvenlik ve KVKK

- Pazaryeri token'ları KMS/Vault'ta şifreli; loglarda maskeli.
- Müşteri mesajlarındaki PII loglanmaz; ham veri saklama süresi tanımlı.
- Tenant izolasyonu Newtype'lar + her sorguda `tenant_id` ile garanti edilir.
- Geri yazma audit log'u tenant bazlı saklanır.

## 8. Ölçeklenme

Başlangıç: modüler monolit, tek Postgres, object storage, birkaç worker süreci.
Büyüme sırası: worker çoğaltma → kuyruk bölümleme → okuma replikaları →
gerekirse ayrı analitik deposu. 0 müşteride Kafka/mikroservis/çok bölge yok.

## 9. MVP Kapsamı ve Yol Haritası

| Aşama | Kapsam | Çıkış kriteri |
|---|---|---|
| Faz 0 | Trendyol read-only senkron + deterministik marj/fiyat uyarıları | 1 pilot satıcı, veri doğru |
| Faz 1 | Onaylı fiyat yazma + AI ilan başlığı önerisi | Echo döngüsü testte kanıtlı |
| Faz 2 | Ceza itiraz taslağı + maliyet defteri paneli | AI marjı ≥ %85 |
| Faz 3 | İkinci pazaryeri (Hepsiburada) + reklam modülü | 2 pazaryeri tek model |
| Faz 4 | İngilizce ürün, Amazon/Etsy | Sınır ötesi gelir |

## 10. Karar Kaydı (ADR-lite)

| Karar | Seçim | Alternatif | Gerekçe |
|---|---|---|---|
| Dil | Rust (çekirdek) | Python/TS | Rate-limit ve doğruluk için; ekip Rust konforuna bağlı |
| Servis yapısı | Modüler monolit | Mikroservis | 0 müşteride operasyon yükü |
| Kuyruk | Bounded mpsc / NATS | Kafka | Basitlik + backpressure |
| Para | `Decimal` + `NUMERIC` | `f64` | Yuvarlama sapması kabul edilemez |
| Yazma güvenliği | Typestate onay | Runtime if | Geçersiz durum derlenmesin |
| AI maliyeti | Tenant bütçe defteri | Sınırsız kullanım | Birim ekonomi |

## 11. Kapsam Dışı (bilinçli)

- Mikroservis, çok bölgeli dağıtım, sınırsız AI kullanımı.
- Fiyat rekabetinde saniye altı gerçek zamanlı yarış (pazaryeri API'leri izin vermez).
- Müşteri verisinin pazaryeri dışına satılması (KVKK).
