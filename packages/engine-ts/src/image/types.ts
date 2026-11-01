// Shared image type (kept separate so decoders do not import the dispatcher).

/** A decoded image: straight-alpha RGBA. */
export interface DecodedImage { readonly width: number; readonly height: number; readonly rgba: Uint8Array }
