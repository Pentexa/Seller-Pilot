"use client";

export default function Error({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <div className="error-page">
      <h1>Bir şeyler ters gitti</h1>
      <p>
        Beklenmeyen bir hata oluştu. Aşağıdaki düğmeyle yeniden deneyebilirsin.
      </p>
      <button onClick={reset}>Yeniden dene</button>
    </div>
  );
}
