import { api } from "../api.js";
import {
  date,
  dateTime,
  escapeHtml,
  icon,
  loadingState,
  modal,
  number,
  pagination,
  bindPagination,
  qs,
  setActions,
  setBusy,
  setTitle,
  statusPill,
  toast,
} from "../ui.js";
import { canFinance, canWrite } from "../state.js";
import { errorMessage, tableEmpty } from "./common.js";

let preview = null;
let result = null;
let selected = new Set();
let importsPage = 1;
const pageSize = 15;

export async function render(container, params = {}) {
  setTitle("Importar Excel", "Cargue el histórico de servicios y pagos sin generar comisiones automáticamente.");
  setActions([
    {
      label: "Actualizar",
      icon: "refresh",
      variant: "secondary",
      onClick: () => {
        preview = null;
        result = null;
        selected = new Set();
        render(container);
      },
    },
  ]);

  if (!canWrite()) {
    container.innerHTML = `
      <div class="card"><div class="card-body">
        <div class="empty-state">
          <span class="empty-icon">${icon("lock", 28)}</span>
          <h3>Acceso restringido</h3>
          <p>Su rol no permite importar datos desde Excel.</p>
        </div>
      </div></div>`;
    return;
  }

  if (result) {
    container.innerHTML = renderResult(container);
    qs("[data-finish]", container)?.addEventListener("click", () => {
      preview = null;
      result = null;
      selected = new Set();
      render(container);
    });
    qs("[data-again]", container)?.addEventListener("click", () => {
      result = null;
      render(container);
    });
    return;
  }

  if (preview) {
    container.innerHTML = renderPreview(container);
    bindPreview(container);
    return;
  }

  container.innerHTML = `
    <div class="stack">
      <section class="card">
        <div class="card-body">
          <div class="dropzone" data-dropzone tabindex="0" role="button" aria-label="Seleccionar archivo Excel">
            <span class="empty-icon">${icon("imports", 30)}</span>
            <h3>Arrastre el archivo Excel aquí</h3>
            <p>o haga clic para seleccionarlo. Formatos admitidos: .xlsx y .xls</p>
            <button type="button" class="btn btn-primary" data-pick>${icon("upload", 15)} Seleccionar archivo</button>
            <input type="file" accept=".xlsx,.xls" data-file hidden />
            <span class="field-help" data-file-name></span>
          </div>
          <div class="notice" style="margin-top:16px">
            ${icon("info", 16)}
            La importación primero crea una <strong>previsualización</strong> con todas las filas.
            Nada se guarda hasta que confirme. Los pagos históricos no generan comisiones.
          </div>
        </div>
      </section>

      <section class="card">
        <header class="card-head">
          <div>
            <h2>Columnas reconocidas</h2>
            <p>Se aceptan variantes de encabezado en español.</p>
          </div>
        </header>
        <div class="card-body">
          <div class="detail-grid">
            <div class="detail-item"><span>Cliente</span><strong>Nombre del cliente · Cliente</strong></div>
            <div class="detail-item"><span>Fecha</span><strong>Fecha · Fecha servicio</strong></div>
            <div class="detail-item"><span>Nota / Pedido</span><strong>Número de nota · Número de pedido</strong></div>
            <div class="detail-item"><span>Descripción</span><strong>Descripción del servicio · Servicio</strong></div>
            <div class="detail-item"><span>Método</span><strong>Método de pago · Forma de pago</strong></div>
            <div class="detail-item"><span>Referencia</span><strong>Referencia · Ref</strong></div>
            <div class="detail-item"><span>Bolívares</span><strong>Monto Bs · Monto en bolívares</strong></div>
            <div class="detail-item"><span>Dólares</span><strong>Monto USD · Monto</strong></div>
          </div>
        </div>
      </section>

      ${
        canFinance()
          ? `<section class="card">
              <header class="card-head">
                <div><h2>Importaciones recientes</h2><p>Historial de archivos procesados.</p></div>
              </header>
              <div data-imports>${loadingState("Cargando historial.")}</div>
            </section>`
          : ""
      }
    </div>
  `;

  const dropzone = qs("[data-dropzone]", container);
  const fileInput = qs("[data-file]", container);
  const pick = qs("[data-pick]", container);
  const fileName = qs("[data-file-name]", container);

  const pickFile = () => fileInput.click();
  pick?.addEventListener("click", (event) => {
    event.stopPropagation();
    pickFile();
  });
  dropzone?.addEventListener("click", pickFile);
  dropzone?.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      pickFile();
    }
  });
  ["dragenter", "dragover"].forEach((name) => {
    dropzone?.addEventListener(name, (event) => {
      event.preventDefault();
      dropzone.classList.add("is-dragging");
    });
  });
  ["dragleave", "drop"].forEach((name) => {
    dropzone?.addEventListener(name, (event) => {
      event.preventDefault();
      dropzone.classList.remove("is-dragging");
    });
  });
  dropzone?.addEventListener("drop", (event) => {
    const file = event.dataTransfer?.files?.[0];
    if (file) upload(file);
  });
  fileInput?.addEventListener("change", () => {
    const file = fileInput.files?.[0];
    if (file) upload(file);
  });

  async function upload(file) {
    if (!/\.(xlsx|xls)$/i.test(file.name)) {
      toast("El archivo debe ser .xlsx o .xls", "error");
      return;
    }
    fileName.textContent = `${file.name} · ${number(file.size / 1024, 1)} KB`;
    dropzone.classList.add("is-busy");
    setBusy(pick, true, "Analizando…");
    try {
      const data = await api.upload("/imports/excel/preview", file);
      preview = data;
      result = null;
      selected = new Set(
        data.rows
          .filter((row) => row.status !== "error")
          .map((row) => row.source_row_number),
      );
      render(container);
    } catch (error) {
      toast(errorMessage(error), "error");
    } finally {
      setBusy(pick, false);
      dropzone.classList.remove("is-busy");
    }
  }

  if (canFinance()) {
    loadImports(container).catch((error) => {
      const root = qs("[data-imports]", container);
      if (root) {
        root.innerHTML = `<div class="card-body"><div class="empty-state compact"><h3>No se pudo cargar el historial</h3><p>${escapeHtml(
          errorMessage(error),
        )}</p></div></div>`;
      }
    });
  }
}

async function loadImports(container) {
  const root = qs("[data-imports]", container);
  if (!root) return;
  const page = await api.get("/imports", { page: importsPage, page_size: pageSize });
  const pager = pagination(page);
  root.innerHTML = `
    <div class="table-wrap">
      <table class="table">
        <thead>
          <tr>
            <th>Archivo</th>
            <th>Estado</th>
            <th class="num">Filas</th>
            <th class="num">Importadas</th>
            <th class="num">Advertencias</th>
            <th class="num">Errores</th>
            <th>Procesada</th>
          </tr>
        </thead>
        <tbody>
          ${
            page.items.length
              ? page.items
                  .map(
                    (item) => `
            <tr>
              <td>
                <span class="cell-main">${escapeHtml(item.file_name)}</span>
                ${item.notes ? `<span class="cell-sub">${escapeHtml(item.notes)}</span>` : ""}
              </td>
              <td>${statusPill(item.status)}</td>
              <td class="num">${number(item.total_rows, 0)}</td>
              <td class="num">${number(item.successful_rows, 0)}</td>
              <td class="num">${number(item.warning_rows, 0)}</td>
              <td class="num">${number(item.error_rows, 0)}</td>
              <td class="nowrap">${dateTime(item.imported_at)}</td>
            </tr>`,
                  )
                  .join("")
              : tableEmpty(7, "Sin importaciones", "Aún no se ha procesado ningún archivo.", "imports")
          }
        </tbody>
      </table>
    </div>
    <div class="table-foot">${pager.html}</div>
  `;
  bindPagination(root, (pageNumber) => {
    importsPage = pageNumber;
    loadImports(container);
  });
}

function renderPreview(container) {
  const rows = preview.rows || [];
  const errorRows = rows.filter((row) => row.status === "error");
  const selectableRows = rows.filter((row) => row.status !== "error");
  const allSelected =
    selectableRows.length > 0 && selectableRows.every((row) => selected.has(row.source_row_number));

  return `
    <div class="stack">
      <section class="card">
        <header class="card-head">
          <div>
            <h2>${escapeHtml(preview.file_name)}</h2>
            <p>Revise las filas detectadas antes de confirmar la importación.</p>
          </div>
          <button type="button" class="btn btn-ghost btn-sm" data-cancel>${icon(
            "x",
            14,
          )} Descartar</button>
        </header>
        <div class="card-body">
          <div class="import-summary">
            <div class="import-stat"><span>Total</span><strong>${number(preview.total_rows, 0)}</strong></div>
            <div class="import-stat"><span>Válidas</span><strong>${number(preview.valid_rows, 0)}</strong></div>
            <div class="import-stat"><span>Advertencias</span><strong>${number(
              preview.warning_rows,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Errores</span><strong>${number(
              preview.error_rows,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Seleccionadas</span><strong data-selected-count>${
              selected.size
            }</strong></div>
          </div>
          ${
            preview.headers?.length
              ? `<div class="field-help" style="margin-top:10px">Columnas detectadas: ${escapeHtml(
                  preview.headers.join(" · "),
                )}</div>`
              : ""
          }
        </div>
      </section>

      <section class="card">
        <header class="card-head">
          <div><h2>Filas del archivo</h2><p>Las filas con error no se pueden importar.</p></div>
          <div class="row-actions">
            <button type="button" class="btn btn-ghost btn-sm" data-select-all>Seleccionar válidas</button>
            <button type="button" class="btn btn-ghost btn-sm" data-clear-all>Limpiar selección</button>
          </div>
        </header>
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr>
                <th style="width:34px">
                  <input type="checkbox" data-check-all ${allSelected ? "checked" : ""} ${
                    selectableRows.length ? "" : "disabled"
                  } aria-label="Seleccionar todas" />
                </th>
                <th>Fila</th>
                <th>Cliente</th>
                <th>Fecha</th>
                <th>Descripción</th>
                <th class="num">Bs</th>
                <th class="num">USD</th>
                <th>Estado</th>
                <th>Observaciones</th>
              </tr>
            </thead>
            <tbody>
              ${
                rows.length
                  ? rows.map((row) => previewRow(row)).join("")
                  : tableEmpty(9, "Archivo vacío", "El archivo no contiene filas de datos.", "imports")
              }
            </tbody>
          </table>
        </div>
        ${
          errorRows.length
            ? `<div class="card-body"><div class="notice">${icon(
                "alert-triangle",
                16,
              )} ${number(errorRows.length, 0)} fila(s) con error serán omitidas automáticamente.</div></div>`
            : ""
        }
      </section>

      <section class="card">
        <div class="card-body">
          <label class="check">
            <input type="checkbox" data-create-customers checked />
            <span>Crear clientes que no existan automáticamente</span>
          </label>
          <div class="notice" style="margin-top:12px">
            ${icon("info", 16)}
            Los servicios importados se registran como finalizados. Si el archivo incluye montos,
            se crea un pago histórico confirmado <strong>sin generar comisiones</strong>.
          </div>
          <div class="row-actions" style="justify-content:flex-end;margin-top:16px">
            <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
            <button type="button" class="btn btn-primary" data-confirm ${
              selected.size ? "" : "disabled"
            }>${icon("check-circle", 15)} Importar seleccionadas</button>
          </div>
        </div>
      </section>
    </div>
  `;
}

function previewRow(row) {
  const messages = [...(row.warnings || []), ...(row.errors || [])];
  const disabled = row.status === "error";
  return `
    <tr class="${disabled ? "is-disabled" : ""}">
      <td>
        <input type="checkbox" data-row="${row.source_row_number}" ${
          selected.has(row.source_row_number) ? "checked" : ""
        } ${disabled ? "disabled" : ""} aria-label="Seleccionar fila ${row.source_row_number}" />
      </td>
      <td class="mono">${row.source_row_number}</td>
      <td>${escapeHtml(row.customer_name || "—")}</td>
      <td class="nowrap">${row.service_date ? date(row.service_date) : "—"}</td>
      <td>
        <span class="cell-main">${escapeHtml(row.description || "—")}</span>
        ${
          row.note_number || row.order_number
            ? `<span class="cell-sub">${[
                row.note_number ? `Nota ${row.note_number}` : "",
                row.order_number ? `Pedido ${row.order_number}` : "",
              ]
                .filter(Boolean)
                .map(escapeHtml)
                .join(" · ")}</span>`
            : ""
        }
      </td>
      <td class="num">${row.amount_bs ? escapeHtml(String(row.amount_bs)) : "—"}</td>
      <td class="num">${row.amount_usd ? escapeHtml(String(row.amount_usd)) : "—"}</td>
      <td>${statusPill(row.status)}</td>
      <td>
        ${
          messages.length
            ? `<span class="import-row-errors">${messages
                .map((message) => escapeHtml(message))
                .join(" · ")}</span>`
            : `<span class="muted small">Sin observaciones</span>`
        }
      </td>
    </tr>
  `;
}

function bindPreview(container) {
  const updateCount = () => {
    const count = qs("[data-selected-count]", container);
    if (count) count.textContent = String(selected.size);
    const confirm = qs("[data-confirm]", container);
    if (confirm) confirm.disabled = selected.size === 0;
  };

  container.querySelectorAll("[data-row]").forEach((checkbox) => {
    checkbox.addEventListener("change", () => {
      const row = Number(checkbox.dataset.row);
      if (checkbox.checked) selected.add(row);
      else selected.delete(row);
      updateCount();
      syncCheckAll(container);
    });
  });

  qs("[data-check-all]", container)?.addEventListener("change", (event) => {
    const checked = event.currentTarget.checked;
    container.querySelectorAll("[data-row]").forEach((checkbox) => {
      if (checkbox.disabled) return;
      checkbox.checked = checked;
      const row = Number(checkbox.dataset.row);
      if (checked) selected.add(row);
      else selected.delete(row);
    });
    updateCount();
  });

  qs("[data-select-all]", container)?.addEventListener("click", () => {
    container.querySelectorAll("[data-row]").forEach((checkbox) => {
      if (checkbox.disabled) return;
      checkbox.checked = true;
      selected.add(Number(checkbox.dataset.row));
    });
    syncCheckAll(container);
    updateCount();
  });

  qs("[data-clear-all]", container)?.addEventListener("click", () => {
    selected.clear();
    container.querySelectorAll("[data-row]").forEach((checkbox) => {
      checkbox.checked = false;
    });
    syncCheckAll(container);
    updateCount();
  });

  container.querySelectorAll("[data-cancel]").forEach((button) => {
    button.addEventListener("click", () => {
      preview = null;
      selected = new Set();
      render(container);
    });
  });

  qs("[data-confirm]", container)?.addEventListener("click", async (event) => {
    if (!selected.size) {
      toast("Seleccione al menos una fila", "error");
      return;
    }
    const createMissing =
      qs("[data-create-customers]", container)?.checked ?? true;
    const accepted = await importConfirmDialog(selected.size, createMissing);
    if (!accepted) return;
    const button = event.currentTarget;
    setBusy(button, true, "Importando…");
    try {
      const data = await api.post("/imports/excel/confirm", {
        import_id: preview.import_id,
        row_numbers: Array.from(selected).sort((a, b) => a - b),
        create_missing_customers: createMissing,
      });
      result = data;
      preview = null;
      selected = new Set();
      toast("Importación procesada correctamente");
      render(container);
    } catch (error) {
      toast(errorMessage(error), "error");
    } finally {
      setBusy(button, false);
    }
  });
}

function syncCheckAll(container) {
  const all = qs("[data-check-all]", container);
  if (!all) return;
  const boxes = Array.from(container.querySelectorAll("[data-row]")).filter(
    (checkbox) => !checkbox.disabled,
  );
  all.checked = boxes.length > 0 && boxes.every((checkbox) => checkbox.checked);
  all.indeterminate = boxes.some((checkbox) => checkbox.checked) && !all.checked;
}

function renderResult(container) {
  const rows = result.rows || [];
  return `
    <div class="stack">
      <section class="card">
        <div class="card-body">
          <div class="empty-state compact">
            <span class="empty-icon text-ok">${icon("check-circle", 30)}</span>
            <h3>Importación completada</h3>
            <p>El archivo fue procesado. Los pagos históricos no generaron comisiones.</p>
          </div>
          <div class="import-summary" style="margin-top:16px">
            <div class="import-stat"><span>Importadas</span><strong>${number(
              result.imported_rows,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Omitidas</span><strong>${number(
              result.skipped_rows,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Con error</span><strong>${number(
              result.error_rows,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Clientes creados</span><strong>${number(
              result.customers_created,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Servicios</span><strong>${number(
              result.services_created,
              0,
            )}</strong></div>
            <div class="import-stat"><span>Pagos</span><strong>${number(
              result.payments_created,
              0,
            )}</strong></div>
          </div>
          <div class="row-actions" style="justify-content:flex-end;margin-top:16px">
            <button type="button" class="btn btn-ghost" data-again>Importar otro archivo</button>
            <button type="button" class="btn btn-primary" data-finish>Finalizar</button>
          </div>
        </div>
      </section>

      <section class="card">
        <header class="card-head"><div><h2>Resultado por fila</h2><p>Detalle del procesamiento.</p></div></header>
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr><th>Fila</th><th>Cliente</th><th>Descripción</th><th>Estado</th><th>Observaciones</th></tr>
            </thead>
            <tbody>
              ${
                rows.length
                  ? rows
                      .map((row) => {
                        const messages = [...(row.warnings || []), ...(row.errors || [])];
                        return `
                        <tr>
                          <td class="mono">${row.source_row_number}</td>
                          <td>${escapeHtml(row.customer_name || "—")}</td>
                          <td>${escapeHtml(row.description || "—")}</td>
                          <td>${statusPill(row.status)}</td>
                          <td>${
                            messages.length
                              ? `<span class="import-row-errors">${messages
                                  .map((message) => escapeHtml(message))
                                  .join(" · ")}</span>`
                              : `<span class="muted small">—</span>`
                          }</td>
                        </tr>`;
                      })
                      .join("")
                  : tableEmpty(5, "Sin detalle", "", "imports")
              }
            </tbody>
          </table>
        </div>
      </section>
    </div>
  `;
}

function importConfirmDialog(count, createMissing) {
  return new Promise((resolve) => {
    let settled = false;
    const instance = modal({
      title: "Confirmar importación",
      size: "sm",
      stack: true,
      body: `
        <p class="confirm-message">Se importarán <strong>${count}</strong> fila(s) seleccionada(s).</p>
        <div class="confirm-details">
          <div><span>Clientes nuevos</span><strong>${createMissing ? "Se crean" : "No se crean"}</strong></div>
          <div><span>Comisiones históricas</span><strong>No se generan</strong></div>
        </div>
      `,
      footer: `
        <button type="button" class="btn btn-ghost" data-cancel>Cancelar</button>
        <button type="button" class="btn btn-primary" data-accept>Importar</button>
      `,
      onMount(root, close) {
        const finish = (value) => {
          if (settled) return;
          settled = true;
          close();
          resolve(value);
        };
        root.querySelector("[data-cancel]").addEventListener("click", () => finish(false));
        root.querySelector(".modal-close").addEventListener("click", () => finish(false));
        root.querySelector("[data-accept]").addEventListener("click", () => finish(true));
      },
    });
    instance.root.addEventListener("mousedown", (event) => {
      if (event.target === instance.root && !settled) {
        settled = true;
        resolve(false);
      }
    });
  });
}
