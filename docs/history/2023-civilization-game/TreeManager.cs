using UnityEngine;
using System.Collections.Generic;

public class TreeManager : MonoBehaviour
{
    public GameObject treePrefab;
    public float spawnInterval = 5f;
    public float treeSpacing = 10f;
    private List<GameObject> existingTrees = new List<GameObject>();
    private float spawnTimer;

    void Start()
    {
        spawnTimer = spawnInterval;
        foreach (var tree in GameObject.FindGameObjectsWithTag("Tree"))
        {
            existingTrees.Add(tree);
        }
    }

    void Update()
    {
        spawnTimer -= Time.deltaTime;
        if (spawnTimer <= 0)
        {
            List<GameObject> newTrees = new List<GameObject>();
            for (int i = existingTrees.Count - 1; i >= 0; i--)
            {
                var tree = existingTrees[i];
                if (tree != null)
                {
                    GameObject newTree = TrySpawnTree(tree.transform.position);
                    if (newTree != null)
                    {
                        newTrees.Add(newTree);
                    }
                }
            }
            existingTrees.AddRange(newTrees);
            existingTrees.RemoveAll(tree => tree == null); // Clean up any null references from destroyed trees
            spawnTimer = spawnInterval;
        }
    }

    GameObject TrySpawnTree(Vector3 basePosition)
    {
        if (treePrefab != null)
        {
            const int maxAttempts = 10;
            int treeLayerMask = LayerMask.GetMask("Trees");

            for (int i = 0; i < maxAttempts; i++)
            {
                Vector3 randomDirection = Random.insideUnitSphere.normalized;
                float distance = Random.Range(10f, 20f);
                Vector3 spawnPosition = basePosition + randomDirection * distance;
                spawnPosition.y = basePosition.y;

                Vector3 boxSize = new Vector3(5, 5, 5);

                // Use the OverlapBox with the layer mask
                Collider[] hitColliders = Physics.OverlapBox(spawnPosition, boxSize / 2, Quaternion.identity, treeLayerMask);

                if (hitColliders.Length == 0)
                {
                    GameObject newTree = Instantiate(treePrefab, spawnPosition, Quaternion.identity);
                    newTree.tag = "Tree";
                    return newTree;
                }
            }
            //Debug.Log("Failed to spawn tree near: " + basePosition + " after " + maxAttempts + " attempts.");
        }
        return null;
    }

    // Visualization in the editor
    void OnDrawGizmosSelected()
    {
        Gizmos.color = Color.red;
        foreach (var tree in existingTrees)
        {
            Gizmos.DrawWireCube(tree.transform.position, new Vector3(5, 5, 5));
        }
    }
}