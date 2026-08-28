/**
 * Control cooperativo de pausa/cancelacion para el escaneo.
 *
 * Es un singleton a proposito: solo puede haber un escaneo a la vez, y asi los 9 scanners
 * y el calculo recursivo de tamanos pueden consultarlo sin que haya que pasar un token
 * por toda la cadena de llamadas.
 */
class ScanControl {
  private _cancelled = false
  private _paused = false
  private waiters: Array<() => void> = []

  get cancelled(): boolean {
    return this._cancelled
  }

  get paused(): boolean {
    return this._paused
  }

  begin(): void {
    this._cancelled = false
    this._paused = false
    this.release()
  }

  cancel(): void {
    this._cancelled = true
    this._paused = false
    // Critico: soltar a todos los que esperan en gate(), o cancelar durante una pausa
    // dejaria el escaneo colgado para siempre.
    this.release()
  }

  pause(): void {
    if (!this._cancelled) this._paused = true
  }

  resume(): void {
    this._paused = false
    this.release()
  }

  /** Espera mientras este pausado. Vuelve enseguida si se cancelo. Nunca lanza. */
  async gate(): Promise<void> {
    while (this._paused && !this._cancelled) {
      await new Promise<void>((resolve) => this.waiters.push(resolve))
    }
  }

  private release(): void {
    const pending = this.waiters
    this.waiters = []
    for (const resolve of pending) resolve()
  }
}

export const scanControl = new ScanControl()
