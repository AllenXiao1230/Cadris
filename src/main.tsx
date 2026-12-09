import React, { lazy, Suspense } from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./components/common/ErrorBoundary";
import "./styles/App.css";

const SecondaryLoupeApp = lazy(() =>
  import("./components/review/SecondaryLoupeApp").then((mod) => ({
    default: mod.SecondaryLoupeApp,
  })),
);

const isSecondaryWindow =
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).get("window") === "secondary";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isSecondaryWindow ? (
        <Suspense fallback={null}>
          <SecondaryLoupeApp />
        </Suspense>
      ) : (
        <App />
      )}
    </ErrorBoundary>
  </React.StrictMode>,
);
