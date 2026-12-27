import type { KeyboardEvent } from 'react'

interface Props<T extends string | number> {
  label: string
  value: T
  options: { id: T; label: string }[]
  onChange: (value: T) => void
}

const STEP: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }

/** Se entra con Tab una sola vez y se elige con las flechas, como en Windows. */
export default function Segmented<T extends string | number>({ label, value, options, onChange }: Props<T>) {
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>): void => {
    const step = STEP[e.key]
    if (!step) return
    e.preventDefault()
    const current = options.findIndex((o) => o.id === value)
    const next = (current + step + options.length) % options.length
    onChange(options[next].id)
    ;(e.currentTarget.children[next] as HTMLElement).focus()
  }
  return (
    <div role="radiogroup" aria-label={label} onKeyDown={onKeyDown} className="inline-flex rounded-[10px] bg-sunken p-1">
      {options.map((o) => (
        <button
          key={o.id}
          role="radio"
          aria-checked={o.id === value}
          tabIndex={o.id === value ? 0 : -1}
          onClick={() => onChange(o.id)}
          className="num h-8 rounded-md px-3 text-sm font-medium text-soft transition-colors hover:text-ink aria-checked:bg-chosen aria-checked:text-ink aria-checked:shadow-[0_1px_2px_rgb(0_0_0/0.14)]"
        >
          {o.label}
        </button>
      ))}
    </div>
  )
}
