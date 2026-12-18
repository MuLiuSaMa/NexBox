/**
 * AI 工具缓存目录的文件明细弹窗。
 *
 * 按需拉取:单个缓存目录动辄上千个文件,扫描阶段不把文件塞进结果里,
 * 用户点「查看全部」才进来。分页而不是一次全渲染 —— 目录规模不可控,
 * 一次塞进 DOM 会让弹窗卡住。
 */
import {
  Box,
  Button,
  Flex,
  HStack,
  Modal,
  ModalBody,
  ModalCloseButton,
  ModalContent,
  ModalFooter,
  ModalHeader,
  Spinner,
  Text,
  VStack,
} from "@chakra-ui/react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen } from "lucide-react";
import { formatSize } from "@/lib/format-size";
import { useColorValue } from "@/hooks/use-color-value";
import { BlurredModalOverlay } from "@/components/special/blurred-modal-overlay";
import type { AiCacheFileList } from "@/types/aiToolCleanup";

/** 每页条数。够看清内容,又不会让弹窗一次渲染太多行。 */
const PAGE_SIZE = 100;

interface AiCacheFileModalProps {
  isOpen: boolean;
  dirPath: string | null;
  dirName: string;
  onClose: () => void;
}

export default function AiCacheFileModal({
  isOpen,
  dirPath,
  dirName,
  onClose,
}: AiCacheFileModalProps) {
  const { t } = useTranslation();
  const cm = useColorValue();
  const headingColor = cm("gray.800", "#ffffff");
  const subTextColor = cm("gray.500", "#ffffff");
  const pathColor = cm("gray.500", "#a0a0a0");
  const modalBg = cm("#ffffff", "#1e2024");

  const [listing, setListing] = useState<AiCacheFileList | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE);

  useEffect(() => {
    if (!isOpen || !dirPath) return;
    let cancelled = false;
    setLoading(true);
    setError("");
    setListing(null);
    setVisibleCount(PAGE_SIZE);

    invoke<AiCacheFileList>("list_ai_cache_files", { path: dirPath })
      .then((result) => {
        if (cancelled) return;
        setListing(result);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen, dirPath]);

  const files = listing?.files ?? [];
  const visibleFiles = files.slice(0, visibleCount);
  const totalSize = files.reduce((sum, file) => sum + file.size, 0);

  return (
    <Modal isOpen={isOpen} onClose={onClose} size="3xl" isCentered scrollBehavior="inside">
      <BlurredModalOverlay />
      <ModalContent bg={modalBg}>
        <ModalHeader fontSize="md" fontWeight="bold" color={headingColor}>
          {dirName || t("storageClean.aiTools.viewAll")}
        </ModalHeader>
        <ModalCloseButton />
        <ModalBody>
          {dirPath && (
            <Text fontSize="xs" color={pathColor} wordBreak="break-all" mb={3}>
              {dirPath}
            </Text>
          )}

          {loading ? (
            <VStack py={10} spacing={3}>
              <Spinner size="lg" />
              <Text fontSize="sm" color={subTextColor}>
                {t("storageClean.aiTools.loadingFiles")}
              </Text>
            </VStack>
          ) : error ? (
            <Text fontSize="sm" color="red.400">
              {error}
            </Text>
          ) : files.length === 0 ? (
            <Text fontSize="sm" color={subTextColor}>
              {t("storageClean.aiTools.noFiles")}
            </Text>
          ) : (
            <VStack align="stretch" spacing={1}>
              {visibleFiles.map((file) => (
                <Flex
                  key={file.path}
                  justify="space-between"
                  align="center"
                  gap={3}
                  py={1}
                  borderBottom="1px solid"
                  borderColor={cm("gray.100", "whiteAlpha.100")}
                >
                  <HStack spacing={2} minW={0} flex={1}>
                    <FolderOpen size={13} />
                    <Text fontSize="xs" color={headingColor} isTruncated title={file.path}>
                      {file.path}
                    </Text>
                  </HStack>
                  <Text fontSize="xs" color={subTextColor} flexShrink={0}>
                    {formatSize(file.size)}
                  </Text>
                </Flex>
              ))}

              {visibleCount < files.length && (
                <Box pt={2}>
                  <Button size="xs" variant="ghost" onClick={() => setVisibleCount((n) => n + PAGE_SIZE)}>
                    {t("storageClean.junkLoadMore")}
                  </Button>
                </Box>
              )}

              {/* 截断必须明说:否则用户会以为"就这么多文件",和目录大小对不上 */}
              {listing?.truncated && (
                <Text fontSize="xs" color="orange.400" pt={2}>
                  {t("storageClean.aiTools.filesTruncated", { count: files.length })}
                </Text>
              )}
            </VStack>
          )}
        </ModalBody>
        <ModalFooter justifyContent="space-between">
          <Text fontSize="xs" color={subTextColor}>
            {files.length > 0 &&
              t("storageClean.aiTools.fileSummary", {
                count: files.length,
                size: formatSize(totalSize),
              })}
          </Text>
          <Button size="sm" onClick={onClose}>
            {t("storageClean.aiTools.close")}
          </Button>
        </ModalFooter>
      </ModalContent>
    </Modal>
  );
}
