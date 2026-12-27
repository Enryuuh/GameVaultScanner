import type { ReactNode } from 'react'

export default function Empty({ title, text, children }: { title: string; text: string; children?: ReactNode }) {
  return (
    <div className="mx-auto max-w-md py-24 text-center">
      <h2 className="text-xl font-semibold">{title}</h2>
      <p className="mt-2 mb-6 text-soft">{text}</p>
      {children}
    </div>
  )
}
