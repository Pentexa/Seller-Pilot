import type { Metadata } from "next";

import "./globals.css";

export const metadata: Metadata = {
  title: "SellerPilot",
  description: "Pazaryeri satıcıları için AI operasyon asistanı",
};

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="tr">
      <body>{children}</body>
    </html>
  );
}
