"use client";

import { useCallback, useEffect, useState, type FormEvent } from "react";

type Money = { amount: string; currency: string };

type Proposal = {
  id: string;
  listing_id: string;
  price: Money;
  status: string;
};

type Order = {
  id: string;
  external_id: string;
  marketplace: string;
  status: string;
  gross_total: Money;
  total_discount: Money;
  ordered_at: string;
  line_count: number;
};

type Listing = {
  id: string;
  barcode: string;
  title: string;
  price: Money;
  quantity: number;
  cost: Money | null;
};

type DeadLetter = {
  id: string;
  proposal_id: string;
  attempts: number;
  last_error: string;
  created_at: string;
};

type AiUsage = {
  spent_micros: number;
  remaining_micros: number | null;
};

type ApiKey = {
  id: string;
  label: string;
  revoked_at: string | null;
};

type CredentialsInfo = {
  marketplace: string;
  seller_id: number;
  updated_at: string;
};

const DEMO_LISTING = "22222222-2222-4222-8222-222222222222";
const DEFAULT_USER_ID = "00000000-0000-4000-8000-000000000001";

const STATUS_LABELS: Record<string, string> = {
  draft: "Onay bekliyor",
  approved: "Onaylandı",
  rejected: "Reddedildi",
};

async function api<T>(path: string, init: RequestInit): Promise<T> {
  const response = await fetch(path, init);
  if (!response.ok) {
    const detail = await response.text();
    let message = detail;
    try {
      const parsed = JSON.parse(detail) as { error?: string };
      if (parsed.error) {
        message = parsed.error;
      }
    } catch {
      // JSON değil: ham metni göster.
    }
    throw new Error(`API ${response.status}: ${message}`);
  }
  if (response.status === 204) {
    // Gövdesiz yanıt (ör. iptal ucu).
    return undefined as T;
  }
  return (await response.json()) as T;
}

function shortId(id: string): string {
  return id.length > 8 ? `${id.slice(0, 8)}…` : id;
}

function formatMicros(micros: number): string {
  const sign = micros < 0 ? "-" : "";
  const cents = Math.round(Math.abs(micros) / 10_000);
  const whole = Math.floor(cents / 100);
  const fraction = (cents % 100).toString().padStart(2, "0");
  return `${sign}${whole}.${fraction}`;
}

function StatusBadge({ status }: { status: string }) {
  return (
    <span className={`badge ${status}`}>
      {STATUS_LABELS[status] ?? status}
    </span>
  );
}

export default function Home() {
  const [apiKey, setApiKey] = useState("");
  const [userId, setUserId] = useState(DEFAULT_USER_ID);
  const [storageReady, setStorageReady] = useState(false);
  const [proposals, setProposals] = useState<Proposal[]>([]);
  const [history, setHistory] = useState<Proposal[]>([]);
  const [orders, setOrders] = useState<Order[]>([]);
  const [listings, setListings] = useState<Listing[]>([]);
  const [deadLetters, setDeadLetters] = useState<DeadLetter[]>([]);
  const [aiUsage, setAiUsage] = useState<AiUsage | null>(null);
  const [apiKeys, setApiKeys] = useState<ApiKey[]>([]);
  const [credentials, setCredentials] = useState<CredentialsInfo[]>([]);
  const [createdKey, setCreatedKey] = useState<string | null>(null);
  const [sellerId, setSellerId] = useState("");
  const [marketplaceKey, setMarketplaceKey] = useState("");
  const [marketplaceSecret, setMarketplaceSecret] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [listingId, setListingId] = useState(DEMO_LISTING);
  const [amount, setAmount] = useState("129.90");
  const [busy, setBusy] = useState(false);

  // Saklanan anahtarı yükle; ancak yüklendikten sonra geri yaz (boş değer ezmesin).
  useEffect(() => {
    const stored = window.localStorage.getItem("sellerpilot.apiKey");
    if (stored) {
      setApiKey(stored);
    }
    setStorageReady(true);
  }, []);

  useEffect(() => {
    if (storageReady) {
      window.localStorage.setItem("sellerpilot.apiKey", apiKey);
    }
  }, [apiKey, storageReady]);

  const load = useCallback(async () => {
    if (!apiKey) {
      setProposals([]);
      setHistory([]);
      setOrders([]);
      setListings([]);
      setDeadLetters([]);
      setAiUsage(null);
      setApiKeys([]);
      setCredentials([]);
      setError(null);
      return;
    }
    try {
      setError(null);
      const headers = { authorization: `Bearer ${apiKey}` };
      const [
        proposalData,
        approvedData,
        rejectedData,
        orderData,
        listingData,
        deadLetterData,
        usageData,
        keyData,
        credentialData,
      ] = await Promise.all([
        api<Proposal[]>("/api/proposals?status=draft", { headers }),
        api<Proposal[]>("/api/proposals?status=approved", { headers }),
        api<Proposal[]>("/api/proposals?status=rejected", { headers }),
        api<Order[]>("/api/orders?limit=10", { headers }),
        api<Listing[]>("/api/listings?limit=50", { headers }),
        api<DeadLetter[]>("/api/dead-letters?limit=20", { headers }),
        api<AiUsage>("/api/ai/usage", { headers }),
        api<ApiKey[]>("/api/keys", { headers }),
        api<CredentialsInfo[]>("/api/marketplace-credentials", { headers }),
      ]);
      setProposals(proposalData);
      setHistory([...approvedData, ...rejectedData]);
      setOrders(orderData);
      setListings(listingData);
      setDeadLetters(deadLetterData);
      setAiUsage(usageData);
      setApiKeys(keyData);
      setCredentials(credentialData);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  }, [apiKey]);

  // Yazarken her tuşta istek atma: 400 ms bekle.
  useEffect(() => {
    const timer = window.setTimeout(() => void load(), 400);
    return () => window.clearTimeout(timer);
  }, [load]);

  async function approve(id: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api<Proposal>(`/api/proposals/${id}/approve`, {
        method: "POST",
        headers: { authorization: `Bearer ${apiKey}`, "x-user-id": userId },
      });
      setNotice("Öneri onaylandı ve kuyruğa (outbox) yazıldı.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function reject(id: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api<Proposal>(`/api/proposals/${id}/reject`, {
        method: "POST",
        headers: { authorization: `Bearer ${apiKey}`, "x-user-id": userId },
      });
      setNotice("Öneri reddedildi.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function generate() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const report = await api<{ scanned: number; created: number }>(
        "/api/proposals/generate",
        { method: "POST", headers: { authorization: `Bearer ${apiKey}` } },
      );
      setNotice(
        `${report.scanned} ilan tarandı, ${report.created} yeni öneri oluşturuldu.`,
      );
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function generateAi(targetListingId: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const proposal = await api<Proposal>("/api/proposals/generate-ai", {
        method: "POST",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${apiKey}`,
        },
        body: JSON.stringify({ listing_id: targetListingId }),
      });
      setNotice(
        `AI önerisi oluşturuldu: ${proposal.price.amount} ${proposal.price.currency}`,
      );
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function editCost(listing: Listing) {
    const input = window.prompt(
      `${listing.barcode} için birim maliyet (${listing.price.currency}); boş bırakırsan temizlenir`,
      listing.cost?.amount ?? "",
    );
    if (input === null) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api<Listing>(`/api/listings/${listing.id}`, {
        method: "PATCH",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${apiKey}`,
        },
        body: JSON.stringify({
          amount: input.trim() === "" ? null : input.trim().replace(",", "."),
          currency: listing.price.currency,
        }),
      });
      setNotice("Maliyet güncellendi.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api<Proposal>("/api/proposals", {
        method: "POST",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${apiKey}`,
        },
        body: JSON.stringify({
          listing_id: listingId,
          amount,
          currency: "TRY",
        }),
      });
      setNotice("Taslak öneri oluşturuldu – listeden onaylayabilirsin.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function saveCredentials(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api("/api/marketplace-credentials/trendyol", {
        method: "PUT",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${apiKey}`,
        },
        body: JSON.stringify({
          seller_id: Number(sellerId),
          api_key: marketplaceKey,
          api_secret: marketplaceSecret,
        }),
      });
      setSellerId("");
      setMarketplaceKey("");
      setMarketplaceSecret("");
      setNotice("Pazaryeri bağlantısı kaydedildi.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function deleteCredentials(marketplace: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api<void>(`/api/marketplace-credentials/${marketplace}`, {
        method: "DELETE",
        headers: { authorization: `Bearer ${apiKey}` },
      });
      setNotice("Pazaryeri bağlantısı kaldırıldı.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function createKey() {
    const label = window.prompt("Anahtar için etiket", "panel");
    if (label === null) {
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const created = await api<{ id: string; label: string; api_key: string }>(
        "/api/keys",
        {
          method: "POST",
          headers: {
            "content-type": "application/json",
            authorization: `Bearer ${apiKey}`,
          },
          body: JSON.stringify({ label }),
        },
      );
      setCreatedKey(created.api_key);
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  async function revokeKey(id: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api<void>(`/api/keys/${id}/revoke`, {
        method: "POST",
        headers: { authorization: `Bearer ${apiKey}` },
      });
      setNotice("Anahtar iptal edildi.");
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">SP</div>
          <div>
            <h1>SellerPilot</h1>
            <p>Pazaryeri operasyon asistanı</p>
          </div>
        </div>

        <section className="panel">
          <div className="panel-head">
            <h2>Bağlantı</h2>
            <span className={`status ${apiKey ? "on" : ""}`}>
              <span className="dot" />
              {apiKey ? "bağlı" : "bağlantı yok"}
            </span>
          </div>
          <div className="stack">
            <label>
              API Anahtarı
              <input
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder="sp_..."
              />
            </label>
            <label>
              Kullanıcı ID (onaylayan)
              <input
                value={userId}
                onChange={(event) => setUserId(event.target.value)}
                placeholder="uuid"
              />
            </label>
          </div>
          <p className="hint">
            Anahtar yoksa:{" "}
            <code>cargo run -p sellerpilot-api --bin sellerpilot-keygen</code>{" "}
            (<code>TENANT_NAME</code> ile)
          </p>
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>AI kullanımı</h2>
          </div>
          {aiUsage ? (
            <div className="usage">
              <div>
                <span className="muted small">Bu ay harcanan</span>
                <strong className="money">
                  {formatMicros(aiUsage.spent_micros)} USD
                </strong>
              </div>
              <div>
                <span className="muted small">Kalan</span>
                <strong className="money">
                  {aiUsage.remaining_micros === null
                    ? "kota yok"
                    : `${formatMicros(aiUsage.remaining_micros)} USD`}
                </strong>
              </div>
            </div>
          ) : (
            <p className="muted">Anahtar girilince yüklenir.</p>
          )}
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>Yeni fiyat önerisi</h2>
          </div>
          <form onSubmit={(event) => void create(event)}>
            <label>
              İlan ID
              <input
                required
                value={listingId}
                onChange={(event) => setListingId(event.target.value)}
                placeholder="uuid"
              />
            </label>
            <label>
              Yeni fiyat (TL)
              <input
                required
                inputMode="decimal"
                value={amount}
                onChange={(event) =>
                  setAmount(event.target.value.replace(",", "."))
                }
                placeholder="129.90"
              />
            </label>
            <button type="submit" disabled={busy || !apiKey}>
              Taslak oluştur
            </button>
          </form>
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>
              API anahtarları <span className="count">({apiKeys.length})</span>
            </h2>
          </div>
          {apiKeys.length === 0 ? (
            <p className="muted">
              {apiKey ? "Anahtar yok." : "Önce bir API anahtarı gir."}
            </p>
          ) : (
            <ul className="list">
              {apiKeys.map((key) => (
                <li key={key.id}>
                  <span>
                    <strong>{key.label}</strong>{" "}
                    <span className={`badge ${key.revoked_at ? "rejected" : "approved"}`}>
                      {key.revoked_at ? "İptal" : "Etkin"}
                    </span>{" "}
                    <span className="muted small">{shortId(key.id)}</span>
                  </span>
                  {key.revoked_at ? null : (
                    <button
                      className="ghost"
                      disabled={busy}
                      onClick={() => void revokeKey(key.id)}
                    >
                      İptal
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <p className="hint">
            <button
              type="button"
              className="link"
              disabled={busy || !apiKey}
              onClick={() => void createKey()}
            >
              Yeni anahtar üret
            </button>{" "}
            – düz metin anahtar yalnızca bir kez gösterilir.
          </p>
          {createdKey ? (
            <p className="banner notice">
              Yeni anahtar (bir daha gösterilmez): <code>{createdKey}</code>
            </p>
          ) : null}
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>Pazaryeri bağlantısı</h2>
          </div>
          {credentials.length === 0 ? (
            <p className="muted">Tanımlı kimlik bilgisi yok.</p>
          ) : (
            <ul className="list">
              {credentials.map((credential) => (
                <li key={credential.marketplace}>
                  <span>
                    <strong>{credential.marketplace}</strong>{" "}
                    <span className="muted small">
                      satıcı {credential.seller_id}
                    </span>
                  </span>
                  <button
                    className="ghost"
                    disabled={busy}
                    onClick={() =>
                      void deleteCredentials(credential.marketplace)
                    }
                  >
                    Kaldır
                  </button>
                </li>
              ))}
            </ul>
          )}
          <form onSubmit={(event) => void saveCredentials(event)}>
            <label>
              Satıcı ID (Trendyol)
              <input
                required
                inputMode="numeric"
                value={sellerId}
                onChange={(event) => setSellerId(event.target.value)}
              />
            </label>
            <label>
              API Key
              <input
                required
                value={marketplaceKey}
                onChange={(event) => setMarketplaceKey(event.target.value)}
              />
            </label>
            <label>
              API Secret
              <input
                required
                type="password"
                value={marketplaceSecret}
                onChange={(event) => setMarketplaceSecret(event.target.value)}
              />
            </label>
            <button type="submit" disabled={busy || !apiKey}>
              Kaydet
            </button>
          </form>
          <p className="hint">Sırlar yalnızca yazılır; arayüzde asla geri gösterilmez.</p>
        </section>
      </aside>

      <main className="content">
        <header className="page-head">
          <div>
            <h1>Operasyon</h1>
            <p>
              AI önerir, sen onaylarsın, worker pazaryerine uygular. Onaysız
              hiçbir değişiklik dışarı çıkmaz.
            </p>
          </div>
        </header>

        {error ? <p className="banner error">{error}</p> : null}
        {notice ? <p className="banner notice">{notice}</p> : null}

        <section className="panel">
          <div className="panel-head">
            <h2>
              Onay bekleyen öneriler{" "}
              <span className="count">({proposals.length})</span>
            </h2>
            <button
              className="ghost"
              disabled={busy || !apiKey}
              onClick={() => void generate()}
            >
              Öneri üret
            </button>
          </div>
          {proposals.length === 0 ? (
            <p className="muted">
              {apiKey ? "Onay bekleyen öneri yok." : "Önce API anahtarını gir."}
            </p>
          ) : (
            <ul className="list">
              {proposals.map((proposal) => (
                <li key={proposal.id}>
                  <div>
                    <strong className="money">
                      {proposal.price.amount} {proposal.price.currency}
                    </strong>{" "}
                    <StatusBadge status={proposal.status} />
                    <div className="muted small">
                      İlan {shortId(proposal.listing_id)} · Öneri{" "}
                      {shortId(proposal.id)}
                    </div>
                  </div>
                  <div className="actions">
                    <button
                      disabled={busy}
                      onClick={() => void approve(proposal.id)}
                    >
                      Onayla
                    </button>
                    <button
                      className="ghost"
                      disabled={busy}
                      onClick={() => void reject(proposal.id)}
                    >
                      Reddet
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>
              İlanlar <span className="count">({listings.length})</span>
            </h2>
          </div>
          {listings.length === 0 ? (
            <p className="muted">
              {apiKey ? "İlan yok." : "Önce API anahtarını gir."}
            </p>
          ) : (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Barkod</th>
                    <th>Başlık</th>
                    <th>Fiyat</th>
                    <th>Maliyet</th>
                    <th>Stok</th>
                    <th>İşlem</th>
                  </tr>
                </thead>
                <tbody>
                  {listings.map((listing) => (
                    <tr key={listing.id}>
                      <td className="mono">{listing.barcode}</td>
                      <td>{listing.title}</td>
                      <td className="money">
                        {listing.price.amount} {listing.price.currency}
                      </td>
                      <td className="money">
                        {listing.cost
                          ? `${listing.cost.amount} ${listing.cost.currency}`
                          : "–"}
                      </td>
                      <td>{listing.quantity}</td>
                      <td>
                        <div className="actions">
                          <button
                            className="ghost"
                            disabled={busy}
                            onClick={() => {
                              setListingId(listing.id);
                              setAmount(listing.price.amount);
                            }}
                          >
                            Forma taşı
                          </button>
                          <button
                            className="ghost"
                            disabled={busy}
                            onClick={() => void editCost(listing)}
                          >
                            Maliyet
                          </button>
                          <button
                            className="ghost"
                            disabled={busy}
                            onClick={() => void generateAi(listing.id)}
                          >
                            AI
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>
              Son siparişler <span className="count">({orders.length})</span>
            </h2>
          </div>
          {orders.length === 0 ? (
            <p className="muted">
              {apiKey ? "Henüz sipariş yok." : "Önce API anahtarını gir."}
            </p>
          ) : (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Sipariş</th>
                    <th>Durum</th>
                    <th>Tutar</th>
                    <th>Satır</th>
                  </tr>
                </thead>
                <tbody>
                  {orders.map((order) => (
                    <tr key={order.id}>
                      <td className="mono">{order.external_id}</td>
                      <td>{order.status}</td>
                      <td className="money">
                        {order.gross_total.amount} {order.gross_total.currency}
                      </td>
                      <td>{order.line_count}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>
              Karar verilmiş öneriler{" "}
              <span className="count">({history.length})</span>
            </h2>
          </div>
          {history.length === 0 ? (
            <p className="muted">Henüz onaylanmış veya reddedilmiş öneri yok.</p>
          ) : (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Fiyat</th>
                    <th>Durum</th>
                    <th>İlan</th>
                  </tr>
                </thead>
                <tbody>
                  {history.map((proposal) => (
                    <tr key={proposal.id}>
                      <td className="money">
                        {proposal.price.amount} {proposal.price.currency}
                      </td>
                      <td>
                        <StatusBadge status={proposal.status} />
                      </td>
                      <td className="mono">{shortId(proposal.listing_id)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>

        <section className="panel">
          <div className="panel-head">
            <h2>
              Ölü mektuplar <span className="count">({deadLetters.length})</span>
            </h2>
          </div>
          {deadLetters.length === 0 ? (
            <p className="muted">
              {apiKey ? "Yürütülemeyen eylem yok." : "Önce API anahtarını gir."}
            </p>
          ) : (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Öneri</th>
                    <th>Deneme</th>
                    <th>Son hata</th>
                  </tr>
                </thead>
                <tbody>
                  {deadLetters.map((letter) => (
                    <tr key={letter.id}>
                      <td className="mono">{shortId(letter.proposal_id)}</td>
                      <td>{letter.attempts}</td>
                      <td className="small">{letter.last_error}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      </main>
    </div>
  );
}
