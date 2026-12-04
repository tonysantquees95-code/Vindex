import test from "node:test";
import assert from "node:assert/strict";
import { alternarNa, buscar, comRecente, lerLista, mover } from "../src/pdf/preferencias.ts";

const L = [{ nome: "Juntar PDF", texto: "Une vários PDFs." }, { nome: "Apagar páginas", texto: "Tira páginas." }, { nome: "Girar PDF", texto: "Gira as páginas." }];

test("busca ignora acento e maiúscula e põe o nome primeiro", () => {
  assert.deepEqual(buscar(L, "PAGINAS").map((x) => x.nome), ["Apagar páginas", "Girar PDF"]);
  assert.deepEqual(buscar(L, "pdf junt").map((x) => x.nome), ["Juntar PDF"]);
  assert.equal(buscar(L, "  ").length, 3);
  assert.equal(buscar(L, "xyz").length, 0);
});
test("recentes: o último vai na frente, sem repetir, no máximo 4", () => {
  assert.deepEqual(comRecente(["a", "b", "c", "d"], "c"), ["c", "a", "b", "d"]);
  assert.deepEqual(comRecente(["a", "b", "c", "d"], "e"), ["e", "a", "b", "c"]);
});
test("favoritos ligam e desligam; lista estragada vira vazia", () => {
  assert.deepEqual(alternarNa(alternarNa([], "a"), "a"), []);
  assert.deepEqual(lerLista("{{"), []);
  assert.deepEqual(lerLista('["a",1,null]'), ["a"]);
});
test("mover página", () => {
  assert.deepEqual(mover([0, 1, 2], 2, 0), [2, 0, 1]);
  assert.deepEqual(mover([0, 1, 2], 0, 9), [0, 1, 2]);
});
