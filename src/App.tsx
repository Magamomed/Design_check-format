/// <reference types="@tauri-apps/api" />

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";

interface ImageResult {
  file: string;
  width: number;
  height: number;
  dpi?: number;
  format: string;
  width_cm?: number;
  height_cm?: number;
}

function App() {
  const [results, setResults] = useState<ImageResult[]>([]);
  const [isLoading, setIsLoading] = useState(false);

  useEffect(() => {
    const unlistenPromise = listen<ImageResult[]>("image-results", (event) => {
      setResults(event.payload);
    });

    return () => {
      unlistenPromise.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    // При старте пробуем обработать файл, если приложение было запущено через "Открыть с помощью"
    (async () => {
      try {
        const initial = await invoke<ImageResult[]>("analyze_startup_args");
        if (Array.isArray(initial) && initial.length > 0) {
          setResults(initial);
        }
      } catch (e) {
        console.error("Ошибка при анализе стартовых аргументов", e);
      }
    })();
  }, []);

  const handleTauriDialog = async () => {
    setIsLoading(true);
    try {
      const files = await open({
        multiple: true,
        filters: [{ name: "TIFF", extensions: ["tif", "tiff"] }],
      });

      if (!Array.isArray(files) || files.length === 0) {
        setIsLoading(false);
        return;
      }

      const result = await invoke<ImageResult[]>("get_image_formats", { paths: files });
      setResults(result);
    } catch (error) {
      console.error("Ошибка при анализе изображений:", error);
      alert("Ошибка при анализе изображений: " + error);
    } finally {
      setIsLoading(false);
    }
  };

  const clearResults = () => {
    setResults([]);
  };

  const getStatusClass = (format: string) => {
    if (format.includes("Неизвестный")) return "status-error";
    if (format.includes("Ошибка")) return "status-warning";
    return "status-success";
  };

  const formatCm = (cm?: number) => {
    if (!cm) return "—";
    return `${Math.round(cm)} см`;
  };

  const recognizedResults = results.filter(r => !r.format.includes("Неизвестный") && !r.format.includes("Ошибка"));
  const unknownResults = results.filter(r => r.format.includes("Неизвестный") || r.format.includes("Ошибка"));

  return (
    <div className="app-container">
      <div className="content-wrapper">
        <div className="header">
          <h1 className="title">Анализ форматов изображений</h1>
          <p className="subtitle">
            Проверка соответствия размеров и DPI стандартам наружной рекламы
          </p>
        </div>

        
        <div className="button-group">
          <button
            onClick={handleTauriDialog}
            disabled={isLoading}
            className="btn btn-primary"
          >
            {isLoading ? (
              <>
                <div className="spinner"></div>
                Анализ...
              </>
            ) : (
              <>
                <svg className="icon" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 16l4.586-4.586a2 2 0 012.828 0L16 16m-2-2l1.586-1.586a2 2 0 012.828 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z" />
                </svg>
                Выбрать изображения
              </>
            )}
          </button>
          
          {results.length > 0 && (
            <button onClick={clearResults} className="btn btn-secondary">
              <svg className="icon" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M6 18L18 6M6 6l12 12" />
              </svg>
              Очистить
            </button>
          )}
        </div>

        
        {results.length > 0 ? (
          <div className="results-container">
            {/* Статистика */}
            <div className="stats-card">
              <div className="stat-item">
                <div className="stat-value">{results.length}</div>
                <div className="stat-label">Всего файлов</div>
              </div>
              <div className="stat-item stat-success">
                <div className="stat-value">{recognizedResults.length}</div>
                <div className="stat-label">Распознано</div>
              </div>
              <div className="stat-item stat-error">
                <div className="stat-value">{unknownResults.length}</div>
                <div className="stat-label">Не распознано</div>
              </div>
            </div>

            {/* Распознанные форматы */}
            {recognizedResults.length > 0 && (
              <div className="results-card">
                <div className="card-header success-header">
                  ✓ Распознанные форматы ({recognizedResults.length})
                </div>
                <div className="table-wrapper">
                  <table className="results-table">
                    <thead>
                      <tr>
                        <th>Файл</th>
                        <th className="text-center">Размер (px)</th>
                        <th className="text-center">Размер (см)</th>
                        <th className="text-center">DPI</th>
                        <th>Формат</th>
                      </tr>
                    </thead>
                    <tbody>
                      {recognizedResults.map((result, index) => (
                        <tr key={index}>
                          <td>
                            <div className="file-cell">
                              <svg className="icon-success" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
                              </svg>
                              <span className="file-name" title={result.file}>
                                {result.file.split(/[\\/]/).pop()}
                              </span>
                            </div>
                          </td>
                          <td className="text-center mono">
                            {result.width} × {result.height}
                          </td>
                          <td className="text-center">
                            {result.width_cm && result.height_cm ? (
                              <span className="size-cm">
                                {formatCm(result.width_cm)} × {formatCm(result.height_cm)}
                              </span>
                            ) : (
                              "—"
                            )}
                          </td>
                          <td className="text-center bold">
                            {result.dpi || "—"}
                          </td>
                          <td>
                            <span className="badge badge-success">
                              {result.format}
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}

            {/* Нераспознанные форматы */}
            {unknownResults.length > 0 && (
              <div className="results-card">
                <div className="card-header error-header">
                  ✗ Нераспознанные форматы ({unknownResults.length})
                </div>
                <div className="table-wrapper">
                  <table className="results-table">
                    <thead>
                      <tr>
                        <th>Файл</th>
                        <th className="text-center">Размер (px)</th>
                        <th className="text-center">Размер (см)</th>
                        <th className="text-center">DPI</th>
                        <th>Статус</th>
                      </tr>
                    </thead>
                    <tbody>
                      {unknownResults.map((result, index) => (
                        <tr key={index}>
                          <td>
                            <div className="file-cell">
                              <svg className="icon-error" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M10 14l2-2m0 0l2-2m-2 2l-2-2m2 2l2 2m7-2a9 9 0 11-18 0 9 9 0 0118 0z" />
                              </svg>
                              <span className="file-name" title={result.file}>
                                {result.file.split(/[\\/]/).pop()}
                              </span>
                            </div>
                          </td>
                          <td className="text-center mono">
                            {result.width} × {result.height}
                          </td>
                          <td className="text-center">
                            {result.width_cm && result.height_cm ? (
                              <span className="size-cm">
                                {formatCm(result.width_cm)} × {formatCm(result.height_cm)}
                              </span>
                            ) : (
                              "—"
                            )}
                          </td>
                          <td className="text-center bold">
                            {result.dpi || "—"}
                          </td>
                          <td>
                            <span className={`badge ${getStatusClass(result.format)}`}>
                              {result.format}
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </div>
        ) : (
          <div className="empty-state">
            <svg className="empty-icon" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={1.5} d="M4 16l4.586-4.586a2 2 0 012.828 0L16 16m-2-2l1.586-1.586a2 2 0 012.828 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z" />
            </svg>
            <h3 className="empty-title">Файлы не выбраны</h3>
            <p className="empty-text">
              Нажмите кнопку "Выбрать изображения" для начала анализа
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

export default App;