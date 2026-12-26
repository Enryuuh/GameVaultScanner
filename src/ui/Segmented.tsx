interface Props<T extends string | number> {
  label: string
  value: T
  options: { id: T; label: string }[]
  onChange: (value: T) => void
}

export default function Segmented<T extends string | number>({ label, value, options, onChange }: Props<T>) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-[10px] bg-sunken p-1">
      {options.map((o) => (
        <button
          key={o.id}
          role="radio"
          aria-checked={o.id === value}
          onClick={() => onChange(o.id)}
          className="num h-8 rounded-md px-3 text-sm font-medium text-soft transition-colors hover:text-ink aria-checked:bg-raised aria-checked:text-ink aria-checked:shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
        >
          {o.label}
        </button>
      ))}
    </div>
  )
}
