import type { ReactNode } from 'react'

/** Titulo y explicacion a la izquierda, contenido a la derecha. */
export default function Group({ title, text, children }: { title: string; text?: string; children: ReactNode }) {
  return (
    <section className="mt-12 grid grid-cols-[15rem_minmax(0,1fr)] gap-x-12 gap-y-3 max-[48rem]:grid-cols-[minmax(0,1fr)]">
      <div className="pt-3">
        <h2 className="text-lg leading-snug font-semibold">{title}</h2>
        {text && <p className="mt-1 text-sm text-soft">{text}</p>}
      </div>
      <div>{children}</div>
    </section>
  )
}
