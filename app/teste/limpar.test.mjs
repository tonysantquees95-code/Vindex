import test from "node:test";
import assert from "node:assert/strict";
import { PDFDocument, PDFName, StandardFonts, degrees } from "@cantoo/pdf-lib";
import { removerMetadados, achatar, porFolha, semExif } from "../src/pdf/limpar.ts";
import { proteger } from "../src/pdf/editar.ts";
import { lerTarjas, tarjaEntre } from "../src/pdf/tarjas.ts";

async function exemplo(n = 3, mexer) {
  const d = await PDFDocument.create();
  const f = await d.embedFont(StandardFonts.Helvetica);
  for (let i = 0; i < n; i++) d.addPage([300, 400]).drawText(`pagina ${i + 1}`, { x: 20, y: 300, font: f, size: 14 });
  mexer?.(d);
  return new Uint8Array(await d.save({ useObjectStreams: false }));
}
const texto = (b) => Buffer.from(b).toString("latin1");
const jpegComExif = Uint8Array.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xe1, 0, 8, 69, 120, 105, 102, 7, 7, 0xff, 0xfe, 0, 4, 65, 66, 0xff, 0xda, 0, 2, 9, 9, 0xff, 0xd9]);

test("semExif tira EXIF e comentário e mantém a imagem", () => {
  assert.deepEqual([...semExif(jpegComExif)], [0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xda, 0, 2, 9, 9, 0xff, 0xd9]);
  const outro = Uint8Array.from([1, 2, 3]);
  assert.equal(semExif(outro), outro);
});

test("remover metadados não deixa o dado escondido no arquivo", async () => {
  const b = await exemplo(2, (d) => {
    d.setTitle("TITULOSECRETO"); d.setAuthor("AUTORSECRETO"); d.setSubject("ASSUNTOSECRETO");
    const xmp = d.context.stream("<x>XMPSECRETO</x>", { Type: "Metadata", Subtype: "XML" });
    d.catalog.set(PDFName.of("Metadata"), d.context.register(xmp));
  });
  assert.ok(texto(b).includes("XMPSECRETO"));
  const l = await removerMetadados(b);
  const d = await PDFDocument.load(l, { updateMetadata: false });
  assert.equal(d.getPageCount(), 2);
  assert.equal(d.getTitle(), undefined);
  assert.equal(d.getAuthor(), undefined);
  assert.equal(d.getProducer(), undefined);
  assert.ok(!d.catalog.has(PDFName.of("Metadata")));
  const cru = texto(await d.save({ useObjectStreams: false, updateFieldAppearances: false }));
  assert.ok(!cru.includes("XMPSECRETO"));
});

test("achatar leva o campo preenchido para a página", async () => {
  const b = await exemplo(1, (d) => { const c = d.getForm().createTextField("nome"); c.setText("Maria"); c.addToPage(d.getPage(0), { x: 20, y: 100, width: 200, height: 30 }); });
  const r = await achatar(b);
  assert.equal(r.achatados, 1);
  assert.equal(r.ficaram, 0);
  const d = await PDFDocument.load(r.dados);
  assert.ok(!d.catalog.has(PDFName.of("AcroForm")));
  assert.equal(d.getPage(0).node.Annots(), undefined);
  assert.equal((await achatar(await exemplo(1))).achatados, 0);
});

test("várias páginas por folha: quantidade e posição da folha", async () => {
  const b = await exemplo(5, (d) => d.getPage(1).setRotation(degrees(90)));
  for (const [n, folhas, deitada] of [[2, 3, true], [4, 2, false], [6, 1, true], [9, 1, false], [16, 1, false]]) {
    const d = await PDFDocument.load(await porFolha(b, n, true));
    assert.equal(d.getPageCount(), folhas, `${n} por folha`);
    assert.equal(d.getPage(0).getWidth() > d.getPage(0).getHeight(), deitada);
  }
  await assert.rejects(() => porFolha(b, 3, true), /quantas/);
});

test("as três funcionam com PDF protegido por senha", async () => {
  const s = await proteger(await exemplo(2), { senha: "segredo1" });
  for (const saida of [await removerMetadados(s, "segredo1"), (await achatar(s, "segredo1")).dados, await porFolha(s, 2, false, "segredo1")]) {
    assert.ok((await PDFDocument.load(saida)).getPageCount() >= 1);
  }
});

test("tarjas: arrasto em qualquer direção e valores inválidos fora", () => {
  const t = tarjaEntre(1, 0.6, 0.5, 0.2, 0.4);
  assert.ok(Math.abs(t.x - 0.2) < 1e-9 && Math.abs(t.w - 0.4) < 1e-9 && Math.abs(t.h - 0.1) < 1e-9);
  assert.equal(tarjaEntre(1, 0.5, 0.5, 0.5, 0.5), null);
  assert.deepEqual(lerTarjas("lixo"), []);
  assert.equal(lerTarjas(JSON.stringify([t, { p: 0, x: 0, y: 0, w: 1, h: 1 }, null])).length, 1);
});
