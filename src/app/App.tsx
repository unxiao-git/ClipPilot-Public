import { ClipboardPage } from "../pages/ClipboardPage";
import { ErrorBoundary } from "./ErrorBoundary";

export function App() {
  return (
    <ErrorBoundary>
      <ClipboardPage />
    </ErrorBoundary>
  );
}
