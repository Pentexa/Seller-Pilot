import type { NextConfig } from "next";

const apiUrl = (process.env.SELLERPILOT_API_URL ?? "http://127.0.0.1:8080").replace(
  /\/+$/,
  "",
);

const nextConfig: NextConfig = {
  // Konteyner dağıtımı için kendi kendine yeten çıktı.
  output: "standalone",
  // Tarayıcıdan API'ye CORS'suz erişim: aynı köken üzerinden proxy.
  async rewrites() {
    return [
      {
        source: "/api/:path*",
        destination: `${apiUrl}/api/:path*`,
      },
    ];
  },
};

export default nextConfig;
