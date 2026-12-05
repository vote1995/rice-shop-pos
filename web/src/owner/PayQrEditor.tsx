//! Per-shop "QR รับเงิน" block of the "ร้าน" page. The static Thai QR IS the
//! account the money lands in, so every change here is money-critical:
//! the current QR (or "ยังไม่ได้ตั้ง") is always shown, the account name the
//! payload pays into is echoed back after a save, and a warning line sits
//! above the actions. Replacing happens two ways — upload a photo of the QR
//! (decoded locally with jsQR, no upload leaves the device) or paste the raw
//! EMVCo payload text. Deleting is a two-tap inline confirm, never a popup.

import { useState } from 'react'
import type { ChangeEvent, FormEvent } from 'react'
import { ApiError, deleteShopPayQr, friendlyError, setShopPayQr } from '../api'
import type { Shop } from '../api'
import { QrSvg } from '../pos/StaticQr'

function fmtTime(v: number | null | undefined): string {
  if (v === null || v === undefined) return '-'
  const d = new Date(v)
  return Number.isNaN(d.getTime()) ? '-' : d.toLocaleString('th-TH')
}

/** Decode the QR payload straight off the owner's photo. 1600 px on the long
 *  side is plenty for a QR while keeping getImageData cheap. Returns null when
 *  the picture has no readable QR; throws when the image itself won't load. */
async function decodeQrImage(file: File): Promise<string | null> {
  const bmp = await createImageBitmap(file)
  try {
    const scale = Math.min(1, 1600 / Math.max(bmp.width, bmp.height))
    const w = Math.max(1, Math.round(bmp.width * scale))
    const h = Math.max(1, Math.round(bmp.height * scale))
    const canvas = document.createElement('canvas')
    canvas.width = w
    canvas.height = h
    const ctx = canvas.getContext('2d', { willReadFrequently: true })
    if (!ctx) throw new Error('2d context unavailable')
    ctx.drawImage(bmp, 0, 0, w, h)
    const img = ctx.getImageData(0, 0, w, h)
    const { default: jsQR } = await import('jsqr')
    const code = jsQR(img.data, w, h)
    return code ? code.data : null
  } finally {
    bmp.close()
  }
}

export default function PayQrEditor({ shop, onSaved }: { shop: Shop; onSaved: () => void }) {
  const [msg, setMsg] = useState('')
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  /** the "วางข้อความ QR แทน" box stays collapsed until the owner opens it */
  const [pasteOpen, setPasteOpen] = useState(false)
  const [text, setText] = useState('')
  /** step 1 of the two-tap delete: the first tap only asks, never deletes */
  const [askDelete, setAskDelete] = useState(false)

  async function save(payload: string) {
    setMsg('')
    setErr('')
    setBusy(true)
    try {
      const qr = await setShopPayQr(shop.id, payload)
      setText('')
      setAskDelete(false)
      setMsg(
        qr.account_name
          ? `บันทึกแล้ว · บัญชี ${qr.account_name}`
          : 'บันทึกแล้ว · QR นี้ไม่มีชื่อบัญชี — สแกนทดสอบให้แน่ใจว่าเงินเข้าบัญชีร้าน',
      )
      onSaved()
    } catch (e) {
      if (e instanceof ApiError && e.code === 'bad_pay_qr') setErr(`QR นี้ใช้ไม่ได้: ${e.message}`)
      else setErr(friendlyError(e))
    } finally {
      setBusy(false)
    }
  }

  async function onFile(e: ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0]
    // clear it so retrying with the SAME file still fires a change event
    e.target.value = ''
    if (!file) return
    setMsg('')
    setErr('')
    setBusy(true)
    try {
      const payload = await decodeQrImage(file)
      if (payload === null) {
        setErr('อ่าน QR ในรูปไม่ได้ ลองรูปที่ชัดกว่านี้')
        return
      }
      await save(payload)
    } catch {
      setErr('อ่านรูปไม่ได้ ลองรูปอื่น')
    } finally {
      setBusy(false)
    }
  }

  function submitText(e: FormEvent) {
    e.preventDefault()
    const t = text.trim()
    if (!t) {
      setMsg('')
      setErr('วางข้อความ QR ก่อนบันทึก')
      return
    }
    void save(t)
  }

  async function remove() {
    setMsg('')
    setErr('')
    setBusy(true)
    try {
      await deleteShopPayQr(shop.id)
      setAskDelete(false)
      onSaved()
    } catch (e) {
      setErr(friendlyError(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="card">
      <h3>QR รับเงิน</h3>
      {shop.pay_qr_payload ? (
        <div className="row">
          <QrSvg data={shop.pay_qr_payload} size={140} />
          <p className="muted small grow">ตั้งไว้เมื่อ {fmtTime(shop.pay_qr_updated_at)}</p>
        </div>
      ) : (
        <p className="muted">ยังไม่ได้ตั้ง QR รับเงิน</p>
      )}
      <p className="muted small">เปลี่ยน QR = เปลี่ยนบัญชีที่รับเงิน ตรวจชื่อบัญชีให้ถูกร้าน</p>
      {msg ? (
        <p className="small" style={{ color: 'var(--success)', fontWeight: 700 }}>
          {msg}
        </p>
      ) : null}
      {err ? (
        <p className="error" role="alert">
          {err}
        </p>
      ) : null}
      <label>
        อัปโหลดรูป QR ถุงเงิน
        <input type="file" accept="image/*" disabled={busy} onChange={(e) => void onFile(e)} />
      </label>
      <button type="button" className="btn ghost" disabled={busy} onClick={() => setPasteOpen(!pasteOpen)}>
        วางข้อความ QR แทน
      </button>
      {pasteOpen ? (
        <form onSubmit={submitText}>
          <textarea
            value={text}
            rows={3}
            placeholder="วางข้อความ QR (เช่น 00020101...)"
            disabled={busy}
            onChange={(e) => setText(e.target.value)}
          />
          <button className="btn primary" type="submit" disabled={busy}>
            บันทึก
          </button>
        </form>
      ) : null}
      {shop.pay_qr_payload ? (
        askDelete ? (
          <div className="row">
            <span className="muted small grow">ลบแล้วร้านจะรับเงินสดอย่างเดียว</span>
            <button type="button" className="btn danger" disabled={busy} onClick={() => void remove()}>
              ยืนยันลบ
            </button>
            <button type="button" className="btn ghost" disabled={busy} onClick={() => setAskDelete(false)}>
              ยกเลิก
            </button>
          </div>
        ) : (
          <button type="button" className="btn danger" disabled={busy} onClick={() => setAskDelete(true)}>
            ลบ QR
          </button>
        )
      ) : null}
    </div>
  )
}
