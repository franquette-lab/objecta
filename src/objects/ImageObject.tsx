import React, { useEffect, useState } from "react";
import { loadBlobUrl } from "../services/tauriApi";

interface ImageObjectProps {
  blobId: string;
}

export const ImageObject: React.FC<ImageObjectProps> = ({ blobId }) => {
  const [src, setSrc] = useState<string | null>(null);

  useEffect(() => {
    let objectUrl: string | null = null;
    loadBlobUrl(blobId)
      .then((url) => {
        objectUrl = url;
        setSrc(url);
      })
      .catch((err) => console.error("Erreur chargement image :", err));

    return () => {
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [blobId]);

  if (!src) return <div style={{ padding: 12, fontSize: 12 }}>Chargement...</div>;

  return (
    <img
      src={src}
      alt="Capture intégrée"
      draggable={false}
      style={{
        width: "100%",
        height: "100%",
        objectFit: "contain",
        display: "block",
        borderBottomLeftRadius: 8,
        borderBottomRightRadius: 8,
      }}
    />
  );
};
