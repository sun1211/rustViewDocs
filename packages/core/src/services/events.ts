export type Unsubscribe = () => void;

export class Emitter<E> {
  private readonly ls = new Set<(e: E) => void>();
  on(l: (e: E) => void): Unsubscribe { this.ls.add(l); return () => { this.ls.delete(l); }; }
  emit(e: E): void { for (const l of [...this.ls]) l(e); }
}
