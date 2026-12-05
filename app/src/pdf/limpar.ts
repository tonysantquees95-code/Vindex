// Remover metadados, achatar e várias páginas por folha. Lógica pura sobre bytes (testada em app/teste/limpar.test.mjs).
import { PDFArray, PDFDict, PDFDocument, PDFName, PDFNumber, PDFRawStream, PDFRef, PDFStream, concatTransformationMatrix, degrees, drawObject, popGraphicsState, pushGraphicsState, rgb, type PDFObject } from "@cantoo/pdf-lib";
import { abrir, SALVAR } from "./editar.ts";

const N = (s: string) => PDFName.of(s);

/** Tira de um JPEG os blocos com EXIF (local, aparelho, data), XMP, IPTC e comentários. A imagem em si não muda. */
export function semExif(j: Uint8Array): Uint8Array {
  if (j[0] !== 0xff || j[1] !== 0xd8) return j;
  const partes: Uint8Array[] = [j.subarray(0, 2)];
  let i = 2, tirou = false;
  while (i + 4 <= j.length && j[i] === 0xff) {
    const marca = j[i + 1]!;
    if (marca === 0xda) break; // daqui em diante é a imagem
    const fim = i + 2 + ((j[i + 2]! << 8) | j[i + 3]!);
    if (fim > j.length) return j;
    if (marca === 0xe1 || marca === 0xed || marca === 0xfe) tirou = true; else partes.push(j.subarray(i, fim));
    i = fim;
  }
  if (!tirou) return j;
  partes.push(j.subarray(i));
  const r = new Uint8Array(partes.reduce((s, p) => s + p.length, 0));
  let k = 0;
  for (const p of partes) { r.set(p, k); k += p.length; }
  return r;
}

/** Apaga os objetos que nada mais usa: sem isso o dado "removido" continuaria escondido dentro do arquivo. */
function apagarSobras(doc: PDFDocument): void {
  const ctx = doc.context, vivos = new Set<PDFRef>(), fila: (PDFObject | undefined)[] = [ctx.trailerInfo.Root];
  while (fila.length) {
    const o = fila.pop();
    if (o instanceof PDFRef) { if (!vivos.has(o)) { vivos.add(o); fila.push(ctx.lookup(o)); } }
    else if (o instanceof PDFDict) for (const [, v] of o.entries()) fila.push(v);
    else if (o instanceof PDFArray) fila.push(...o.asArray());
    else if (o instanceof PDFStream) fila.push(o.dict);
  }
  for (const [ref] of ctx.enumerateIndirectObjects()) if (!vivos.has(ref)) ctx.delete(ref);
}

/** "Limpar tudo": título, autor, programa, datas, XMP, miniaturas, autor de comentários e EXIF das fotos JPEG. */
export async function removerMetadados(dados: Uint8Array, senha?: string): Promise<Uint8Array> {
  const doc = await abrir(dados, senha), ctx = doc.context;
  ctx.trailerInfo.Info = undefined;
  ctx.trailerInfo.ID = undefined;
  const limpar = (d: PDFDict) => {
    for (const k of ["Metadata", "PieceInfo", "LastModified", "Thumb"]) d.delete(N(k));
    if (d.get(N("Type")) === N("Annot") || (d.has(N("Subtype")) && d.has(N("Rect")))) for (const k of ["T", "M", "CreationDate", "NM", "Subj"]) {
      // em campo de formulário, T é o nome do campo e precisa ficar
      if (!(k === "T" && d.get(N("Subtype")) === N("Widget"))) d.delete(N(k));
    }
  };
  for (const [ref, o] of ctx.enumerateIndirectObjects()) {
    if (o instanceof PDFDict) {
      limpar(o);
      const anots = o.lookup(N("Annots"));
      if (anots instanceof PDFArray) for (let i = 0; i < anots.size(); i++) { const a = anots.lookup(i); if (a instanceof PDFDict) limpar(a); }
    } else if (o instanceof PDFStream) {
      limpar(o.dict);
      if (o instanceof PDFRawStream && o.dict.get(N("Subtype")) === N("Image") && o.dict.get(N("Filter"))?.toString().replace(/[[\]\s]/g, "") === "/DCTDecode") {
        const limpo = semExif(o.contents);
        if (limpo !== o.contents) ctx.assign(ref, PDFRawStream.of(o.dict, limpo));
      }
    }
  }
  apagarSobras(doc);
  return doc.save({ ...SALVAR, updateFieldAppearances: false });
}

/** Passa o que está "por cima" (formulários, assinaturas, carimbos, anotações) para dentro da página. Links continuam. */
async function achatarDocumento(doc: PDFDocument): Promise<{ achatados: number; ficaram: number }> {
  const ctx = doc.context;
  if (doc.catalog.has(N("AcroForm"))) {
    try {
      const form = doc.getForm();
      const refazer = form.acroForm.dict.get(N("NeedAppearances"))?.toString() === "true";
      if (refazer) for (const f of form.getFields()) form.markFieldAsDirty(f.ref);
      form.updateFieldAppearances();
    } catch { /* letra que a fonte padrão não tem: usa a aparência que o arquivo já traz */ }
  }
  let achatados = 0, ficaram = 0, campos = 0;
  for (const pagina of doc.getPages()) {
    const anots = pagina.node.Annots();
    if (!anots) continue;
    const sobram: PDFObject[] = [];
    for (let i = 0; i < anots.size(); i++) {
      const bruto = anots.get(i), a = anots.lookup(i);
      if (!(a instanceof PDFDict)) continue;
      const tipo = a.get(N("Subtype"));
      if (tipo === N("Link")) { sobram.push(bruto); continue; }
      if (tipo === N("Popup")) continue;
      const marcas = a.lookup(N("F"));
      if (marcas instanceof PDFNumber && marcas.asNumber() & (2 | 32)) continue; // escondida
      const ap = a.lookup(N("AP"));
      let ref = ap instanceof PDFDict ? ap.get(N("N")) : undefined;
      const normal = ref ? ctx.lookup(ref) : undefined;
      if (normal instanceof PDFDict) { const estado = a.get(N("AS")); ref = estado instanceof PDFName ? normal.get(estado) : undefined; if (!ref) continue; } // caixa desmarcada: nada a desenhar
      const forma = ref ? ctx.lookup(ref) : undefined;
      const rect = a.lookup(N("Rect"));
      if (!(ref instanceof PDFRef) || !(forma instanceof PDFStream) || !(rect instanceof PDFArray)) { sobram.push(bruto); ficaram++; if (tipo === N("Widget")) campos++; continue; }
      const numeros = (x: PDFObject | undefined, padrao: number[]) => (x instanceof PDFArray ? x.asArray().map((v) => (ctx.lookup(v) as PDFNumber).asNumber()) : padrao);
      const r = numeros(rect, []), b = numeros(forma.dict.lookup(N("BBox")), [0, 0, r[2]! - r[0]!, r[3]! - r[1]!]), m = numeros(forma.dict.lookup(N("Matrix")), [1, 0, 0, 1, 0, 0]);
      const cantos = [[b[0]!, b[1]!], [b[2]!, b[1]!], [b[0]!, b[3]!], [b[2]!, b[3]!]].map(([x, y]) => [m[0]! * x! + m[2]! * y! + m[4]!, m[1]! * x! + m[3]! * y! + m[5]!]);
      const xs = cantos.map((c) => c[0]!), ys = cantos.map((c) => c[1]!);
      const larg = Math.max(...xs) - Math.min(...xs), alt = Math.max(...ys) - Math.min(...ys);
      if (!larg || !alt) continue;
      const sx = Math.abs(r[2]! - r[0]!) / larg, sy = Math.abs(r[3]! - r[1]!) / alt;
      forma.dict.set(N("Type"), N("XObject"));
      forma.dict.set(N("Subtype"), N("Form"));
      const nome = pagina.node.newXObject("Achatado", ref);
      pagina.pushOperators(pushGraphicsState(), concatTransformationMatrix(sx, 0, 0, sy, Math.min(r[0]!, r[2]!) - Math.min(...xs) * sx, Math.min(r[1]!, r[3]!) - Math.min(...ys) * sy), drawObject(nome), popGraphicsState());
      achatados++;
    }
    if (sobram.length) pagina.node.set(N("Annots"), ctx.obj(sobram)); else pagina.node.delete(N("Annots"));
  }
  if (!campos) doc.catalog.delete(N("AcroForm"));
  return { achatados, ficaram };
}

export async function achatar(dados: Uint8Array, senha?: string): Promise<{ dados: Uint8Array; achatados: number; ficaram: number }> {
  const doc = await abrir(dados, senha);
  const r = await achatarDocumento(doc);
  apagarSobras(doc);
  return { dados: await doc.save({ ...SALVAR, updateFieldAppearances: false }), ...r };
}

/** colunas, linhas e se a folha A4 fica deitada. */
export const GRADES: Record<number, [number, number, boolean]> = { 2: [2, 1, true], 4: [2, 2, false], 6: [3, 2, true], 9: [3, 3, false], 16: [4, 4, false] };

/** Várias páginas em cada folha A4, da esquerda para a direita e de cima para baixo. */
export async function porFolha(dados: Uint8Array, quantas: number, borda: boolean, senha?: string): Promise<Uint8Array> {
  const grade = GRADES[quantas];
  if (!grade) throw new Error("Escolha quantas páginas por folha.");
  const [colunas, linhas, deitada] = grade;
  const origem = await abrir(dados, senha);
  await achatarDocumento(origem); // o que está por cima (assinatura, campos) não pode sumir
  const saida = await PDFDocument.create();
  const [W, H] = deitada ? [841.89, 595.28] : [595.28, 841.89];
  const margem = 18, vao = 10, cw = (W - margem * 2 - vao * (colunas - 1)) / colunas, ch = (H - margem * 2 - vao * (linhas - 1)) / linhas;
  const paginas = origem.getPages();
  let folha = saida.addPage([W, H]);
  for (let i = 0; i < paginas.length; i++) {
    const k = i % quantas;
    if (i && !k) folha = saida.addPage([W, H]);
    const p = paginas[i]!, c = p.getCropBox(), giro = ((p.getRotation().angle % 360) + 360) % 360;
    const [vw, vh] = giro % 180 ? [c.height, c.width] : [c.width, c.height]; // tamanho como a pessoa vê
    const s = Math.min(cw / vw, ch / vh), lw = vw * s, lh = vh * s;
    const X = margem + (k % colunas) * (cw + vao) + (cw - lw) / 2, Y = H - margem - (Math.floor(k / colunas) + 1) * ch - Math.floor(k / colunas) * vao + (ch - lh) / 2;
    if (p.node.Contents()) {
      const e = await saida.embedPage(p, { left: c.x, bottom: c.y, right: c.x + c.width, top: c.y + c.height });
      const [x, y] = giro === 90 ? [X, Y + c.width * s] : giro === 180 ? [X + c.width * s, Y + c.height * s] : giro === 270 ? [X + c.height * s, Y] : [X, Y];
      folha.drawPage(e, { x, y, xScale: s, yScale: s, rotate: degrees(-giro) });
    }
    if (borda) folha.drawRectangle({ x: X, y: Y, width: lw, height: lh, borderColor: rgb(0.6, 0.6, 0.6), borderWidth: 0.7 });
  }
  return saida.save(SALVAR);
}
