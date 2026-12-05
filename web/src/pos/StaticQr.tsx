//! The shop's STATIC QR (the Thai QR / EMVCo payload the owner saved on the
//! "ร้าน" page). No charge is created and nothing is polled: the customer
//! scans the shop's QR and types the amount in their own banking app, so the
//! money lands in the shop's own account. The staff is the one who closes the
//! bill — "ได้รับเงินแล้ว" asks once, then "ยืนยัน" POSTs /pay
//! (method 'promptpay', status 'manual' on the server).

import { useMemo, useState } from 'react'
import qrcode from 'qrcode-generator'

/** 2500 -> "฿25". Money stays integer satang everywhere in this file. */
function fmtBaht(satang: number): string {
  return `฿${(satang / 100).toLocaleString('th-TH', { maximumFractionDigits: 2 })}`
}

/** The EMV payload as an SVG path (crisp at any size, no image request). */
export function QrSvg({ data, size = 260 }: { data: string; size?: number }) {
  const { n, d } = useMemo(() => {
    const q = qrcode(0, 'M')
    q.addData(data, 'Byte')
    q.make()
    const n = q.getModuleCount()
    let d = ''
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < n; x++) if (q.isDark(y, x)) d += `M${x} ${y}h1v1h-1z`
    }
    return { n, d }
  }, [data])
  return (
    <svg
      viewBox={`-2 -2 ${n + 4} ${n + 4}`}
      width={size}
      height={size}
      style={{ maxWidth: '100%', height: 'auto' }}
      role="img"
      aria-label="QR รับเงิน"
      shapeRendering="crispEdges"
    >
      <rect x={-2} y={-2} width={n + 4} height={n + 4} fill="#fff" />
      <path d={d} fill="#000" />
    </svg>
  )
}

/**
 * The pay sheet's QR panel: the static shop QR, the amount the customer must
 * type themselves, and the staff-only "the money arrived" two-tap confirm
 * (a wrong tap must never close a bill, so the first tap only asks).
 */
export default function StaticQr({
  payload,
  amount,
  queueNumber,
  busy,
  onConfirm,
}: {
  /** the shop's saved Thai QR payload (menu.pay_qr) */
  payload: string
  /** the bill total, INTEGER satang */
  amount: number
  queueNumber: number
  busy: boolean
  /** "ยืนยัน" of the two-tap confirm: pay this bill as promptpay (manual) */
  onConfirm: () => void
}) {
  /** true once the first tap asked "did you hear the money?" */
  const [asked, setAsked] = useState(false)

  return (
    <div className="pos-qr">
      <div className="pos-qr-box">
        <QrSvg data={payload} />
      </div>
      <span className="pos-qr-amount">{fmtBaht(amount)}</span>
      <span className="muted small">ให้ลูกค้าสแกนแล้วกรอกยอดนี้เอง</span>
      <span className="muted small">คิว #{queueNumber}</span>
      {asked ? (
        <>
          <span style={{ fontSize: 15, fontWeight: 700, textAlign: 'center' }}>
            ได้ยินเสียงเงินเข้า {fmtBaht(amount)} แล้ว?
          </span>
          <div style={{ display: 'flex', gap: 8, width: '100%' }}>
            <button
              type="button"
              className="pos-qr-btn"
              style={{ flex: 1, width: 'auto' }}
              disabled={busy}
              onClick={onConfirm}
            >
              ยืนยัน
            </button>
            <button
              type="button"
              className="btn ghost"
              style={{ flex: 'none', minHeight: 52 }}
              disabled={busy}
              onClick={() => setAsked(false)}
            >
              ยังไม่ได้
            </button>
          </div>
        </>
      ) : (
        <button type="button" className="pos-qr-btn" disabled={busy} onClick={() => setAsked(true)}>
          ได้รับเงินแล้ว
        </button>
      )}
    </div>
  )
}
